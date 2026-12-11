//! Zona resmi dari rekomendasi MAGMA (CLAUDE.md §6.4).
//!
//! Zona disimpan lengkap dengan `mode`, `source`, `magma_published_at`, dan
//! `recommendation_text` verbatim. Konversi teks rekomendasi ke geometri hanya
//! dijalankan untuk pola yang jelas (radius dari kawah & perluasan sektoral);
//! pola yang ambigu ditandai `ManualVerificationRequired` tanpa menebak.

use serde::{Deserialize, Serialize};

use crate::{LatLon, OperationalMode, bearing_degrees, haversine_meters};

/// Kotak pembatas geografis untuk percepatan pruning spasial.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BoundingBox {
    pub min_lat: f64,
    pub max_lat: f64,
    pub min_lon: f64,
    pub max_lon: f64,
}

impl BoundingBox {
    #[must_use]
    pub fn contains(&self, p: LatLon) -> bool {
        p.lat >= self.min_lat
            && p.lat <= self.max_lat
            && p.lon >= self.min_lon
            && p.lon <= self.max_lon
    }

    #[must_use]
    pub fn intersects(&self, other: &Self) -> bool {
        self.min_lat <= other.max_lat
            && self.max_lat >= other.min_lat
            && self.min_lon <= other.max_lon
            && self.max_lon >= other.min_lon
    }

    #[must_use]
    pub fn from_circle(center: LatLon, radius_meters: f64) -> Self {
        const METERS_PER_DEG_LAT: f64 = 111_320.0;
        let dlat = (radius_meters / METERS_PER_DEG_LAT).abs();
        let cos_lat = center.lat.to_radians().cos().abs().max(0.01);
        let dlon = (radius_meters / (METERS_PER_DEG_LAT * cos_lat)).abs();
        Self {
            min_lat: (center.lat - dlat).max(-90.0),
            max_lat: (center.lat + dlat).min(90.0),
            min_lon: (center.lon - dlon).max(-180.0),
            max_lon: (center.lon + dlon).min(180.0),
        }
    }

    #[must_use]
    pub fn from_points(points: &[LatLon]) -> Option<Self> {
        let first = points.first()?;
        let mut bbox = Self {
            min_lat: first.lat,
            max_lat: first.lat,
            min_lon: first.lon,
            max_lon: first.lon,
        };
        for p in &points[1..] {
            bbox.min_lat = bbox.min_lat.min(p.lat);
            bbox.max_lat = bbox.max_lat.max(p.lat);
            bbox.min_lon = bbox.min_lon.min(p.lon);
            bbox.max_lon = bbox.max_lon.max(p.lon);
        }
        Some(bbox)
    }
}

/// Representasi geometri zona bahaya resmi.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ZoneGeometry {
    /// Lingkaran radius penuh dari titik pusat kawah/aktivitas.
    Circle { center: LatLon, radius_meters: f64 },
    /// Lingkaran dasar ditambah perluasan sektoral pada rentang azimuth searah jarum jam.
    Sectoral {
        center: LatLon,
        base_radius_meters: f64,
        sector_radius_meters: f64,
        start_bearing_deg: f64,
        end_bearing_deg: f64,
    },
    /// Poligon eksplisit (misal KRB resmi PVMBG).
    Polygon { ring: Vec<LatLon> },
    /// Teks rekomendasi tidak memiliki pola geometris yang pasti -> wajib verifikasi manual.
    ManualVerificationRequired { reason: String },
}

impl ZoneGeometry {
    #[must_use]
    pub fn bounding_box(&self) -> Option<BoundingBox> {
        match self {
            Self::Circle {
                center,
                radius_meters,
            } => Some(BoundingBox::from_circle(*center, *radius_meters)),
            Self::Sectoral {
                center,
                base_radius_meters,
                sector_radius_meters,
                ..
            } => Some(BoundingBox::from_circle(
                *center,
                base_radius_meters.max(*sector_radius_meters),
            )),
            Self::Polygon { ring } => BoundingBox::from_points(ring),
            Self::ManualVerificationRequired { .. } => None,
        }
    }

    /// Menguji apakah koordinat `point` berada di dalam geometri zona.
    #[must_use]
    pub fn contains(&self, point: LatLon) -> bool {
        if let Some(bbox) = self.bounding_box()
            && !bbox.contains(point)
        {
            return false;
        }
        match self {
            Self::Circle {
                center,
                radius_meters,
            } => haversine_meters(*center, point) <= *radius_meters,
            Self::Sectoral {
                center,
                base_radius_meters,
                sector_radius_meters,
                start_bearing_deg,
                end_bearing_deg,
            } => {
                let dist = haversine_meters(*center, point);
                if dist <= *base_radius_meters {
                    return true;
                }
                if dist <= *sector_radius_meters {
                    let bearing = bearing_degrees(*center, point);
                    return bearing_in_sector(bearing, *start_bearing_deg, *end_bearing_deg);
                }
                false
            }
            Self::Polygon { ring } => point_in_polygon(point, ring),
            Self::ManualVerificationRequired { .. } => false,
        }
    }

    /// Menguji apakah segmen garis `[a, b]` memotong atau masuk ke dalam geometri zona.
    #[must_use]
    pub fn intersects_segment(&self, a: LatLon, b: LatLon) -> bool {
        let Some(zone_bbox) = self.bounding_box() else {
            return false;
        };
        let seg_bbox = BoundingBox {
            min_lat: a.lat.min(b.lat),
            max_lat: a.lat.max(b.lat),
            min_lon: a.lon.min(b.lon),
            max_lon: a.lon.max(b.lon),
        };
        if !zone_bbox.intersects(&seg_bbox) {
            return false;
        }

        if self.contains(a) || self.contains(b) {
            return true;
        }

        match self {
            Self::Polygon { ring } => segment_intersects_polygon(a, b, ring),
            Self::Circle { .. } | Self::Sectoral { .. } => {
                // Sampling adaptif sepanjang segmen untuk menangkap segmen yang melintas
                // tanpa titik ujung di dalam lingkaran/sektor.
                let total_m = haversine_meters(a, b);
                let steps = (total_m / 25.0).ceil();
                let count = if steps.is_finite() && steps > 1.0 {
                    #[expect(
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        reason = "langkah sampling segmen dibatasi 4..=2000"
                    )]
                    let n = (steps as usize).clamp(4, 2_000);
                    n
                } else {
                    4
                };
                for idx in 1..count {
                    #[expect(
                        clippy::cast_precision_loss,
                        reason = "indeks dan jumlah langkah kecil (<= 2000)"
                    )]
                    let t = (idx as f64) / (count as f64);
                    let mid = LatLon {
                        lat: a.lat + (b.lat - a.lat) * t,
                        lon: a.lon + (b.lon - a.lon) * t,
                    };
                    if self.contains(mid) {
                        return true;
                    }
                }
                false
            }
            Self::ManualVerificationRequired { .. } => false,
        }
    }
}

/// Zona bahaya resmi yang diturunkan dari rekomendasi MAGMA.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OfficialZone {
    pub zone_id: String,
    pub volcano_code: String,
    pub mode: OperationalMode,
    pub source: String,
    pub magma_published_at: u64,
    /// Teks rekomendasi resmi MAGMA (disimpan dan ditampilkan verbatim).
    pub recommendation_text: String,
    pub geometry: ZoneGeometry,
}

impl OfficialZone {
    /// Membangun zona resmi dengan mem-parse pola geometri yang jelas dari teks
    /// rekomendasi MAGMA. Bila tidak yakin, menghasilkan `ManualVerificationRequired`.
    #[must_use]
    pub fn from_magma_recommendation(
        zone_id: impl Into<String>,
        volcano_code: impl Into<String>,
        mode: OperationalMode,
        source: impl Into<String>,
        magma_published_at: u64,
        crater_center: LatLon,
        recommendation_text: impl Into<String>,
    ) -> Self {
        let text = recommendation_text.into();
        let geometry = parse_recommendation_geometry(crater_center, &text);
        Self {
            zone_id: zone_id.into(),
            volcano_code: volcano_code.into(),
            mode,
            source: source.into(),
            magma_published_at,
            recommendation_text: text,
            geometry,
        }
    }

    #[must_use]
    pub const fn needs_manual_verification(&self) -> bool {
        matches!(
            self.geometry,
            ZoneGeometry::ManualVerificationRequired { .. }
        )
    }
}

/// Mem-parse teks rekomendasi MAGMA menjadi geometri hanya untuk pola yang eksplisit
/// (radius dari kawah/pusat aktivitas dan perluasan sektoral arah mata angin).
#[must_use]
pub fn parse_recommendation_geometry(center: LatLon, recommendation_text: &str) -> ZoneGeometry {
    let lower = recommendation_text.to_ascii_lowercase();

    // Pola ambigu seperti batas sungai/lembah tanpa radius angka yang jelas -> jangan menebak.
    let radii = extract_km_values(&lower);
    let Some(&base_km) = radii.first() else {
        return ZoneGeometry::ManualVerificationRequired {
            reason:
                "tidak ditemukan jarak radius numerik (km) yang eksplisit pada teks rekomendasi"
                    .to_owned(),
        };
    };

    if base_km <= 0.0 || base_km > 100.0 {
        return ZoneGeometry::ManualVerificationRequired {
            reason: "nilai radius di luar rentang kewajaran zona bahaya gunung api".to_owned(),
        };
    }

    let mentions_crater = lower.contains("kawah")
        || lower.contains("pusat aktivitas")
        || lower.contains("puncak")
        || lower.contains("pusat erupsi");
    if !mentions_crater {
        return ZoneGeometry::ManualVerificationRequired {
            reason: "titik acuan radius (kawah/pusat aktivitas/puncak) tidak disebut eksplisit"
                .to_owned(),
        };
    }

    // Cek apakah ada perluasan sektoral dengan jarak kedua dan arah mata angin yang jelas.
    if lower.contains("sektoral")
        && let Some(&sector_km) = radii.get(1)
        && sector_km > base_km
        && sector_km <= 100.0
        && let Some((start_deg, end_deg)) = extract_sector_bearings(&lower)
    {
        return ZoneGeometry::Sectoral {
            center,
            base_radius_meters: base_km * 1_000.0,
            sector_radius_meters: sector_km * 1_000.0,
            start_bearing_deg: start_deg,
            end_bearing_deg: end_deg,
        };
    }

    if lower.contains("sektoral") && radii.len() < 2 {
        return ZoneGeometry::ManualVerificationRequired {
            reason: "perluasan sektoral disebut tetapi jarak atau batas sektor tidak lengkap"
                .to_owned(),
        };
    }

    ZoneGeometry::Circle {
        center,
        radius_meters: base_km * 1_000.0,
    }
}

fn extract_km_values(lower_text: &str) -> Vec<f64> {
    let mut values = Vec::new();
    let tokens: Vec<&str> = lower_text
        .split(|c: char| c.is_whitespace() || matches!(c, '(' | ')' | ';' | ':'))
        .filter(|t| !t.is_empty())
        .collect();

    for (idx, token) in tokens.iter().enumerate() {
        let cleaned = token.trim_end_matches([',', '.']);
        if matches!(cleaned, "km" | "kilometer") {
            if idx > 0
                && let Some(val) = parse_decimal_id(tokens[idx - 1].trim_end_matches([',', '.']))
            {
                values.push(val);
            }
            continue;
        }
        if let Some(num_part) = cleaned.strip_suffix("km")
            && !num_part.is_empty()
            && let Some(val) = parse_decimal_id(num_part)
        {
            values.push(val);
        }
    }
    values
}

fn parse_decimal_id(raw: &str) -> Option<f64> {
    let normalized = raw.replace(',', ".");
    let val: f64 = normalized.parse().ok()?;
    if val.is_finite() { Some(val) } else { None }
}

fn extract_sector_bearings(lower_text: &str) -> Option<(f64, f64)> {
    // Urutkan kompas majemuk sebelum arah utama agar "tenggara" tidak cocok dengan "timur".
    const DIRECTIONS: [(&str, f64); 8] = [
        ("timur laut", 45.0),
        ("tenggara", 135.0),
        ("barat daya", 225.0),
        ("barat laut", 315.0),
        ("utara", 0.0),
        ("timur", 90.0),
        ("selatan", 180.0),
        ("barat", 270.0),
    ];

    let mut found: Vec<(usize, f64)> = Vec::new();
    for (name, deg) in DIRECTIONS {
        if let Some(pos) = lower_text.find(name) {
            // Hindari kecocokan ganda pada substring arah majemuk
            let overlaps = found
                .iter()
                .any(|(existing_pos, _)| existing_pos.abs_diff(pos) < 6);
            if !overlaps {
                found.push((pos, deg));
            }
        }
    }

    found.sort_by_key(|(pos, _)| *pos);
    match found.as_slice() {
        [(_, single)] => Some(((*single - 22.5 + 360.0) % 360.0, (*single + 22.5) % 360.0)),
        [(_, first), (_, second), ..] => Some((*first, *second)),
        [] => None,
    }
}

fn bearing_in_sector(bearing: f64, start_deg: f64, end_deg: f64) -> bool {
    let b = (bearing + 360.0) % 360.0;
    let s = (start_deg + 360.0) % 360.0;
    let e = (end_deg + 360.0) % 360.0;
    if s <= e {
        b >= s && b <= e
    } else {
        b >= s || b <= e
    }
}

fn point_in_polygon(point: LatLon, ring: &[LatLon]) -> bool {
    if ring.len() < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = ring.len() - 1;
    for i in 0..ring.len() {
        let vi = ring[i];
        let vj = ring[j];
        let intersects = ((vi.lat > point.lat) != (vj.lat > point.lat))
            && (point.lon
                < (vj.lon - vi.lon) * (point.lat - vi.lat) / (vj.lat - vi.lat + f64::EPSILON)
                    + vi.lon);
        if intersects {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn segment_intersects_polygon(a: LatLon, b: LatLon, ring: &[LatLon]) -> bool {
    if ring.len() < 2 {
        return false;
    }
    for i in 0..ring.len() {
        let c = ring[i];
        let d = ring[(i + 1) % ring.len()];
        if segments_intersect(a, b, c, d) {
            return true;
        }
    }
    false
}

fn segments_intersect(p1: LatLon, p2: LatLon, q1: LatLon, q2: LatLon) -> bool {
    let o1 = orientation(p1, p2, q1);
    let o2 = orientation(p1, p2, q2);
    let o3 = orientation(q1, q2, p1);
    let o4 = orientation(q1, q2, p2);
    o1 != o2 && o3 != o4
}

fn orientation(a: LatLon, b: LatLon, c: LatLon) -> i8 {
    let val = (b.lon - a.lon) * (c.lat - b.lat) - (b.lat - a.lat) * (c.lon - b.lon);
    if val.abs() <= 1e-12 {
        0
    } else if val > 0.0 {
        1
    } else {
        -1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_clear_circle_and_sectoral_recommendations_and_flags_ambiguous() {
        let marapi = LatLon::new(-0.3808, 100.4736).unwrap();

        let circle_zone = OfficialZone::from_magma_recommendation(
            "z-marapi-1",
            "MAR",
            OperationalMode::Live,
            "MAGMA Indonesia, PVMBG",
            1_796_860_000,
            marapi,
            "Masyarakat tidak diperbolehkan memasuki wilayah radius 3 km dari pusat aktivitas (Kawah Verbeek).",
        );
        assert!(matches!(
            circle_zone.geometry,
            ZoneGeometry::Circle {
                radius_meters, ..
            } if (radius_meters - 3_000.0).abs() < 1e-6
        ));

        let sectoral_zone = OfficialZone::from_magma_recommendation(
            "z-semeru-1",
            "SMR",
            OperationalMode::Live,
            "MAGMA Indonesia, PVMBG",
            1_796_860_000,
            LatLon::new(-8.1077, 112.9220).unwrap(),
            "Tidak beraktivitas dalam radius 3 km dari kawah/puncak dan sektoral ke arah tenggara - selatan sejauh 5 km.",
        );
        assert!(matches!(
            sectoral_zone.geometry,
            ZoneGeometry::Sectoral {
                base_radius_meters,
                sector_radius_meters,
                ..
            } if (base_radius_meters - 3_000.0).abs() < 1e-6
                && (sector_radius_meters - 5_000.0).abs() < 1e-6
        ));

        let ambiguous = OfficialZone::from_magma_recommendation(
            "z-ambig-1",
            "SMR",
            OperationalMode::Live,
            "MAGMA Indonesia, PVMBG",
            1_796_860_000,
            marapi,
            "Waspadai potensi awan panas guguran di sepanjang aliran sungai yang berhulu di puncak.",
        );
        assert!(ambiguous.needs_manual_verification());
    }
}
