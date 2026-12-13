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

/// Mem-parse teks rekomendasi MAGMA menjadi geometri hanya untuk dua pola yang eksplisit.
///
/// 1. **Lingkaran:** tepat satu jarak (km), titik acuan kawah/puncak disebut, dan tidak ada
///    kata "sektor"/"perluasan".
/// 2. **Perluasan sektoral:** tepat dua jarak; jarak dasar muncul sebelum kata "sektoral",
///    jarak sektor muncul di klausa yang sama setelahnya, dan arahnya terikat ke frasa
///    "arah …"/"bagian …" di klausa itu (satu arah, atau dua arah bersebelahan).
///
/// Semua bentuk lain (beberapa jarak, beberapa sektor, arah yang tidak terikat ke jaraknya,
/// mis. "Kabupaten Halmahera Barat") menghasilkan `ManualVerificationRequired` — tidak menebak
/// (CLAUDE.md §6.4).
#[must_use]
pub fn parse_recommendation_geometry(center: LatLon, recommendation_text: &str) -> ZoneGeometry {
    // `to_ascii_lowercase` menjaga panjang byte, jadi posisi di `lower` sama dengan di teks asli.
    let lower = recommendation_text.to_ascii_lowercase();
    let manual = |reason: &str| ZoneGeometry::ManualVerificationRequired {
        reason: reason.to_owned(),
    };

    let mentions = extract_km_mentions(&lower);
    if mentions.is_empty() {
        return manual(
            "tidak ditemukan jarak radius numerik (km) yang eksplisit pada teks rekomendasi",
        );
    }
    if mentions
        .iter()
        .any(|m| m.km <= 0.0 || m.km > MAX_ZONE_RADIUS_KM)
    {
        return manual("nilai jarak di luar rentang kewajaran zona bahaya gunung api");
    }

    let mentions_crater = lower.contains("kawah")
        || lower.contains("pusat aktivitas")
        || lower.contains("puncak")
        || lower.contains("pusat erupsi");
    if !mentions_crater {
        return manual("titik acuan radius (kawah/pusat aktivitas/puncak) tidak disebut eksplisit");
    }

    let mentions_sector = lower.contains("sektor") || lower.contains("perluasan");
    if !mentions_sector {
        return match mentions.as_slice() {
            [only] => ZoneGeometry::Circle {
                center,
                radius_meters: only.km * 1_000.0,
            },
            _ => {
                manual("teks memuat lebih dari satu jarak (km); bentuk zona tidak dapat dipastikan")
            }
        };
    }

    let [base, sector] = mentions.as_slice() else {
        return manual(
            "sektor/perluasan disebut dengan jumlah jarak selain dua; bentuk zona tidak dapat dipastikan",
        );
    };
    let Some(sektoral_pos) = lower.find("sektoral") else {
        return manual("kata sektor/perluasan disebut tanpa pola perluasan sektoral yang lengkap");
    };
    let clause_end = clause_end(&lower, sektoral_pos);
    if !(base.pos < sektoral_pos && sector.pos > sektoral_pos && sector.pos < clause_end) {
        return manual(
            "jarak dasar dan jarak sektor tidak terikat jelas ke frasa perluasan sektoral",
        );
    }
    if sector.km <= base.km {
        return manual("jarak sektor tidak lebih jauh dari radius dasar");
    }
    let Some((start_deg, end_deg)) = bound_sector_bearings(&lower[sektoral_pos..clause_end]) else {
        return manual(
            "arah perluasan sektoral tidak terikat jelas ke frasa \"arah\"/\"bagian\" pada klausanya",
        );
    };

    ZoneGeometry::Sectoral {
        center,
        base_radius_meters: base.km * 1_000.0,
        sector_radius_meters: sector.km * 1_000.0,
        start_bearing_deg: start_deg,
        end_bearing_deg: end_deg,
    }
}

/// Batas atas kewajaran jarak zona bahaya gunung api (km).
const MAX_ZONE_RADIUS_KM: f64 = 100.0;

/// Satu penyebutan jarak "X km" beserta posisi byte angkanya di teks.
#[derive(Debug, Clone, Copy)]
struct KmMention {
    pos: usize,
    km: f64,
}

/// Token teks beserta posisi byte awalnya.
fn tokens_with_pos(text: &str) -> Vec<(usize, &str)> {
    let is_sep = |c: char| c.is_whitespace() || matches!(c, '(' | ')' | ';' | ':');
    let mut tokens = Vec::new();
    let mut start: Option<usize> = None;
    for (idx, ch) in text.char_indices() {
        if is_sep(ch) {
            if let Some(s) = start.take() {
                tokens.push((s, &text[s..idx]));
            }
        } else if start.is_none() {
            start = Some(idx);
        }
    }
    if let Some(s) = start {
        tokens.push((s, &text[s..]));
    }
    tokens
}

fn extract_km_mentions(lower_text: &str) -> Vec<KmMention> {
    let tokens = tokens_with_pos(lower_text);
    let mut mentions = Vec::new();
    for (idx, (pos, token)) in tokens.iter().enumerate() {
        let cleaned = token.trim_end_matches([',', '.']);
        if matches!(cleaned, "km" | "kilometer") {
            if let Some((prev_pos, prev)) = idx.checked_sub(1).and_then(|i| tokens.get(i))
                && let Some(km) = parse_decimal_id(prev.trim_end_matches([',', '.']))
            {
                mentions.push(KmMention { pos: *prev_pos, km });
            }
            continue;
        }
        if let Some(num_part) = cleaned.strip_suffix("km")
            && !num_part.is_empty()
            && let Some(km) = parse_decimal_id(num_part)
        {
            mentions.push(KmMention { pos: *pos, km });
        }
    }
    mentions
}

fn parse_decimal_id(raw: &str) -> Option<f64> {
    let normalized = raw.replace(',', ".");
    let val: f64 = normalized.parse().ok()?;
    if val.is_finite() { Some(val) } else { None }
}

/// Akhir klausa yang dimulai di `from`: titik (bukan pemisah desimal) atau titik koma
/// pertama, atau akhir teks.
fn clause_end(lower_text: &str, from: usize) -> usize {
    let bytes = lower_text.as_bytes();
    for idx in from..bytes.len() {
        match bytes[idx] {
            b';' => return idx,
            b'.' => {
                let digit_before = idx > 0 && bytes[idx - 1].is_ascii_digit();
                let digit_after = bytes.get(idx + 1).is_some_and(u8::is_ascii_digit);
                if !(digit_before && digit_after) {
                    return idx;
                }
            }
            _ => {}
        }
    }
    bytes.len()
}

/// Arah mata angin; arah majemuk didahulukan agar "tenggara" tidak terbaca "timur".
const DIRECTIONS: [(&str, f64); 8] = [
    ("timur laut", 45.0),
    ("barat daya", 225.0),
    ("barat laut", 315.0),
    ("tenggara", 135.0),
    ("utara", 0.0),
    ("timur", 90.0),
    ("selatan", 180.0),
    ("barat", 270.0),
];

/// Kata dasar arah; setiap arah (majemuk atau tunggal) memuat tepat satu kata ini.
const DIRECTION_HEADS: [&str; 5] = ["utara", "timur", "selatan", "barat", "tenggara"];

fn direction_at(text: &str) -> Option<(f64, usize)> {
    DIRECTIONS.iter().find_map(|(name, deg)| {
        let rest = text.strip_prefix(name)?;
        // Harus berakhir di batas kata ("barat" bukan awal "baratan").
        let boundary = rest.chars().next().is_none_or(|c| !c.is_alphabetic());
        boundary.then_some((*deg, name.len()))
    })
}

/// Satu frasa arah setelah "arah"/"bagian": satu arah, atau dua arah yang dihubungkan
/// "-", "–", "hingga", atau "sampai".
fn direction_run(text: &str) -> Option<Vec<f64>> {
    let (first, used) = direction_at(text)?;
    let rest = text[used..].trim_start();
    for connector in ["-", "–", "hingga ", "sampai "] {
        if let Some(after) = rest.strip_prefix(connector)
            && let Some((second, _)) = direction_at(after.trim_start())
        {
            return Some(vec![first, second]);
        }
    }
    Some(vec![first])
}

/// Sudut sektor dari klausa perluasan sektoral. `None` bila tidak ada tepat satu frasa arah
/// yang terikat, atau bila klausa memuat kata arah lain di luar frasa itu.
fn bound_sector_bearings(clause: &str) -> Option<(f64, f64)> {
    let mut runs = Vec::new();
    for keyword in ["arah ", "bagian "] {
        for (idx, _) in clause.match_indices(keyword) {
            let after = clause[idx + keyword.len()..].trim_start();
            if let Some(run) = direction_run(after) {
                runs.push(run);
            }
        }
    }
    let [run] = runs.as_slice() else {
        return None;
    };

    // A word that merely starts with a direction head still names a direction: "baratlaut"
    // (written without a space) or the 16-point "barat-baratlaut". Counting it keeps a
    // half-recognised phrase from becoming a sector.
    let direction_words = clause
        .split(|c: char| !c.is_alphabetic())
        .filter(|word| DIRECTION_HEADS.iter().any(|head| word.starts_with(head)))
        .count();
    if direction_words != run.len() {
        return None;
    }

    match run.as_slice() {
        [single] => Some(((single - 22.5 + 360.0) % 360.0, (single + 22.5) % 360.0)),
        [a, b] => {
            let clockwise = (b - a + 360.0) % 360.0;
            if clockwise == 0.0 || (clockwise - 180.0).abs() < f64::EPSILON {
                None
            } else if clockwise < 180.0 {
                Some((*a, *b))
            } else {
                Some((*b, *a))
            }
        }
        _ => None,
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

    fn parse(text: &str) -> ZoneGeometry {
        parse_recommendation_geometry(LatLon::new(-7.54, 110.44).unwrap(), text)
    }

    /// Teks dengan struktur seperti VAR MAGMA 10 Des 2026 (MER, SMR, LEW, DEM, IBU) yang
    /// disebut di review PR #1. Ini rekaan berstruktur sama, bukan kutipan verbatim:
    /// beberapa jarak, beberapa sektor, atau arah yang tidak terikat ke jaraknya.
    #[test]
    fn multi_distance_and_unbound_sector_texts_require_manual_verification() {
        let cases = [
            (
                "MER-like",
                "Potensi bahaya berupa guguran lava dan awan panas pada sektor selatan-barat daya \
                 meliputi Sungai Boyong sejauh maksimal 5 km, Sungai Bedog, Krasak, Bebeng sejauh \
                 maksimal 7 km. Pada sektor tenggara meliputi Sungai Woro sejauh maksimal 3 km dan \
                 Sungai Gendol 5 km. Lontaran material vulkanik dapat menjangkau radius 3 km dari puncak.",
            ),
            (
                "SMR-like",
                "Tidak melakukan aktivitas apa pun di sektor tenggara di sepanjang Besuk Kobokan \
                 sejauh 13 km dari puncak (pusat erupsi). Di luar jarak tersebut, masyarakat tidak \
                 beraktivitas pada jarak 500 m dari tepi sungai karena berpotensi terlanda perluasan \
                 awan panas dan aliran lahar hingga jarak 17 km dari puncak. Tidak beraktivitas \
                 dalam radius 5 km dari kawah/puncak.",
            ),
            (
                "LEW-like",
                "Masyarakat tidak melakukan aktivitas apa pun dalam radius 2 km dari pusat erupsi \
                 dan sektoral 3 km pada arah Utara-Timur Laut dan Barat Daya-Selatan.",
            ),
            (
                "DEM-like",
                "Masyarakat tidak mendekati kawah dalam radius 1 km dan sektor 2 km ke arah \
                 bukaan kawah.",
            ),
            (
                "IBU-like",
                "Masyarakat tidak beraktivitas dalam radius 2 km dari kawah aktif dengan perluasan \
                 sektoral 3,5 km di bagian utara bukaan kawah, Kabupaten Halmahera Barat.",
            ),
            (
                "two radii, no sector words",
                "Tidak beraktivitas dalam radius 3 km dari kawah; wisatawan dalam radius 4 km.",
            ),
        ];
        for (label, text) in cases {
            assert!(
                matches!(parse(text), ZoneGeometry::ManualVerificationRequired { .. }),
                "{label} must not be guessed: {:?}",
                parse(text)
            );
        }
    }

    #[test]
    fn single_bound_direction_gives_a_narrow_sector_and_adjacent_pairs_take_the_short_arc() {
        let single = parse(
            "Tidak beraktivitas dalam radius 2 km dari kawah dan perluasan sektoral 3,5 km ke arah utara.",
        );
        assert!(
            matches!(
                single,
                ZoneGeometry::Sectoral { start_bearing_deg, end_bearing_deg, sector_radius_meters, .. }
                    if (start_bearing_deg - 337.5).abs() < 1e-9
                        && (end_bearing_deg - 22.5).abs() < 1e-9
                        && (sector_radius_meters - 3_500.0).abs() < 1e-6
            ),
            "{single:?}"
        );

        let reversed = parse(
            "Tidak beraktivitas dalam radius 3 km dari puncak dan sektoral ke arah selatan - tenggara sejauh 5 km.",
        );
        assert!(
            matches!(
                reversed,
                ZoneGeometry::Sectoral { start_bearing_deg, end_bearing_deg, .. }
                    if (start_bearing_deg - 135.0).abs() < 1e-9 && (end_bearing_deg - 180.0).abs() < 1e-9
            ),
            "{reversed:?}"
        );

        let opposite = parse(
            "Tidak beraktivitas dalam radius 3 km dari puncak dan sektoral ke arah utara - selatan sejauh 5 km.",
        );
        assert!(
            matches!(opposite, ZoneGeometry::ManualVerificationRequired { .. }),
            "{opposite:?}"
        );
    }

    #[test]
    fn hyphenated_sixteen_point_direction_requires_manual_verification() {
        // Pattern from the Soputan VAR of 10 Dec 2026: "barat-baratlaut" is one 16-point
        // direction (west-northwest). Reading only its leading "barat" gave a west sector,
        // 22.5 degrees off.
        let wnw = parse(
            "Tidak beraktivitas dalam radius 1.5 km dari puncak dan dalam wilayah sektoral arah barat-baratlaut sejauh 2.5 km.",
        );
        assert!(
            matches!(wnw, ZoneGeometry::ManualVerificationRequired { .. }),
            "{wnw:?}"
        );
    }

    #[test]
    fn spaced_compound_direction_keeps_its_sector() {
        let northwest = parse(
            "Tidak beraktivitas dalam radius 1.5 km dari puncak dan dalam wilayah sektoral arah barat laut sejauh 2.5 km.",
        );
        assert!(
            matches!(
                northwest,
                ZoneGeometry::Sectoral { start_bearing_deg, end_bearing_deg, .. }
                    if (start_bearing_deg - 292.5).abs() < 1e-9 && (end_bearing_deg - 337.5).abs() < 1e-9
            ),
            "{northwest:?}"
        );
    }
}
