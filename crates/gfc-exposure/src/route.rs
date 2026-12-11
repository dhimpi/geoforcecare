//! Cek keterpaparan rute saat booking — Pilar 1 pengetahuan risiko (CLAUDE.md §6.4).
//!
//! Mengevaluasi rute pendakian terhadap zona bahaya aktif dengan isolasi ketat
//! antara `OperationalMode::Live` dan `OperationalMode::Simulasi`. Teks
//! rekomendasi resmi dari MAGMA selalu ikut dikembalikan verbatim.

use serde::{Deserialize, Serialize};

use crate::zone::OfficialZone;
use crate::{ExposureError, LatLon, OperationalMode};

/// Satu temuan zona bahaya yang memotong atau menyentuh rute pendakian.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteExposureHit {
    pub zone_id: String,
    pub volcano_code: String,
    pub source: String,
    pub magma_published_at: u64,
    /// Teks rekomendasi resmi MAGMA (verbatim).
    pub recommendation_text: String,
    pub needs_manual_verification: bool,
    pub intersecting_segments: Vec<usize>,
}

/// Laporan hasil pengecekan keterpaparan rute (`POST /api/v1/booking/check`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteExposureReport {
    pub mode: OperationalMode,
    pub blocked_by_active_zone: bool,
    pub manual_review_zones: Vec<RouteExposureHit>,
    pub intersecting_zones: Vec<RouteExposureHit>,
}

/// Memeriksa apakah rute pendakian `waypoints` menembus zona resmi pada `mode` tertentu.
///
/// Zona dari mode lain (misal SIMULASI saat kueri LIVE) diabaikan sepenuhnya.
///
/// # Errors
/// [`ExposureError::EmptyRoute`] jika `waypoints.len() < 2`.
pub fn check_route_exposure(
    waypoints: &[LatLon],
    zones: &[OfficialZone],
    mode: OperationalMode,
) -> Result<RouteExposureReport, ExposureError> {
    if waypoints.len() < 2 {
        return Err(ExposureError::EmptyRoute);
    }

    let mut intersecting_zones = Vec::new();
    let mut manual_review_zones = Vec::new();

    for zone in zones.iter().filter(|z| z.mode == mode) {
        if zone.needs_manual_verification() {
            manual_review_zones.push(RouteExposureHit {
                zone_id: zone.zone_id.clone(),
                volcano_code: zone.volcano_code.clone(),
                source: zone.source.clone(),
                magma_published_at: zone.magma_published_at,
                recommendation_text: zone.recommendation_text.clone(),
                needs_manual_verification: true,
                intersecting_segments: Vec::new(),
            });
            continue;
        }

        let mut hit_segments = Vec::new();
        for (seg_idx, pair) in waypoints.windows(2).enumerate() {
            if zone.geometry.intersects_segment(pair[0], pair[1]) {
                hit_segments.push(seg_idx);
            }
        }

        if !hit_segments.is_empty() {
            intersecting_zones.push(RouteExposureHit {
                zone_id: zone.zone_id.clone(),
                volcano_code: zone.volcano_code.clone(),
                source: zone.source.clone(),
                magma_published_at: zone.magma_published_at,
                recommendation_text: zone.recommendation_text.clone(),
                needs_manual_verification: false,
                intersecting_segments: hit_segments,
            });
        }
    }

    let blocked_by_active_zone = !intersecting_zones.is_empty();
    Ok(RouteExposureReport {
        mode,
        blocked_by_active_zone,
        manual_review_zones,
        intersecting_zones,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn route_exposure_blocks_crossing_route_and_isolates_modes() {
        let crater = LatLon::new(-0.3808, 100.4736).unwrap();
        let live_zone = OfficialZone::from_magma_recommendation(
            "z-live",
            "MAR",
            OperationalMode::Live,
            "MAGMA Indonesia, PVMBG",
            1_796_860_000,
            crater,
            "Dilarang memasuki radius 3 km dari pusat aktivitas (Kawah Verbeek).",
        );
        let sim_zone = OfficialZone::from_magma_recommendation(
            "z-sim",
            "MAR",
            OperationalMode::Simulasi,
            "SIMULASI",
            1_796_860_100,
            crater,
            "Dilarang memasuki radius 10 km dari pusat aktivitas (Kawah Verbeek).",
        );

        // Jalur berada ~4 km dari kawah: aman di LIVE (3 km), terpapar di SIMULASI (10 km)
        let route = vec![
            LatLon::new(-0.4180, 100.4600).unwrap(),
            LatLon::new(-0.4180, 100.4900).unwrap(),
        ];

        let live_report = check_route_exposure(
            &route,
            &[live_zone.clone(), sim_zone.clone()],
            OperationalMode::Live,
        )
        .unwrap();
        assert!(!live_report.blocked_by_active_zone);

        let sim_report =
            check_route_exposure(&route, &[live_zone, sim_zone], OperationalMode::Simulasi)
                .unwrap();
        assert!(sim_report.blocked_by_active_zone);
        assert_eq!(sim_report.intersecting_zones[0].zone_id, "z-sim");
    }
}
