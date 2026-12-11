//! Headcount seketika per zona dan ekspektasi keterpaparan berbasis posterior —
//! Pilar 4 kesiapan respons (CLAUDE.md §6.4).
//!
//! Query `OperationalMode::Live` tidak pernah membaca baris `OperationalMode::Simulasi`
//! dan sebaliknya.

use serde::{Deserialize, Serialize};

use crate::zone::OfficialZone;
use crate::{ExposureError, LatLon, OperationalMode};

/// Titik kehadiran terkini satu pendaki/trip yang sudah terverifikasi ledger.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PresenceSnapshot {
    pub trip_id: [u8; 16],
    pub mode: OperationalMode,
    pub position: LatLon,
    pub sos: bool,
    pub moving: bool,
    pub off_trail: bool,
}

/// Hasil perhitungan *headcount* deterministik pada satu zona bahaya.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZoneHeadcount {
    pub zone_id: String,
    pub mode: OperationalMode,
    pub total_inside: usize,
    pub sos_count: usize,
    pub stationary_count: usize,
    pub off_trail_count: usize,
    pub exposed_trip_ids: Vec<[u8; 16]>,
}

/// Menghitung jumlah pendaki yang berada di dalam `zone` untuk `mode` tertentu.
///
/// # Errors
/// [`ExposureError::ModeMismatch`] jika `zone.mode != mode`.
pub fn headcount(
    zone: &OfficialZone,
    snapshots: &[PresenceSnapshot],
    mode: OperationalMode,
) -> Result<ZoneHeadcount, ExposureError> {
    if zone.mode != mode {
        return Err(ExposureError::ModeMismatch);
    }

    let mut exposed_trip_ids = Vec::new();
    let mut sos_count = 0usize;
    let mut stationary_count = 0usize;
    let mut off_trail_count = 0usize;

    for snap in snapshots.iter().filter(|s| s.mode == mode) {
        if zone.geometry.contains(snap.position) {
            exposed_trip_ids.push(snap.trip_id);
            if snap.sos {
                sos_count += 1;
            }
            if !snap.moving {
                stationary_count += 1;
            }
            if snap.off_trail {
                off_trail_count += 1;
            }
        }
    }

    Ok(ZoneHeadcount {
        zone_id: zone.zone_id.clone(),
        mode,
        total_inside: exposed_trip_ids.len(),
        sos_count,
        stationary_count,
        off_trail_count,
        exposed_trip_ids,
    })
}

/// Satu sampel partikel / hipotesis lokasi dalam distribusi posterior ML (`ml/position`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PosteriorPoint {
    pub position: LatLon,
    pub probability: f64,
}

/// Distribusi posterior lokasi untuk satu perjalanan (`trip_id`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TripPosterior {
    pub trip_id: [u8; 16],
    pub mode: OperationalMode,
    pub samples: Vec<PosteriorPoint>,
}

/// Ringkasan probabilitas keterpaparan satu perjalanan terhadap zona.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TripExposureProbability {
    pub trip_id: [u8; 16],
    pub exposure_probability: f64,
}

/// Ekspektasi jumlah orang terpapar beserta interval kepercayaan 95% dari posterior ML.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExposedPosteriorSummary {
    pub zone_id: String,
    pub mode: OperationalMode,
    pub expected_count: f64,
    pub ci95_lower: f64,
    pub ci95_upper: f64,
    pub per_trip: Vec<TripExposureProbability>,
}

/// Menghitung `exposed_set(zone, posterior)` -> ekspektasi jumlah orang terpapar
/// dan interval 95% (model Poisson-binomial) dengan isolasi mode ketat.
///
/// # Errors
/// [`ExposureError::ModeMismatch`] jika `zone.mode != mode`, atau
/// [`ExposureError::InvalidProbability`] jika bobot probabilitas berada di luar `0.0..=1.0`.
pub fn exposed_set(
    zone: &OfficialZone,
    posteriors: &[TripPosterior],
    mode: OperationalMode,
) -> Result<ExposedPosteriorSummary, ExposureError> {
    if zone.mode != mode {
        return Err(ExposureError::ModeMismatch);
    }

    let mut expected_count = 0.0f64;
    let mut variance = 0.0f64;
    let mut per_trip = Vec::new();
    let mut active_trips = 0usize;

    for trip in posteriors.iter().filter(|t| t.mode == mode) {
        let mut p_inside = 0.0f64;
        for sample in &trip.samples {
            if !sample.probability.is_finite() || !(0.0..=1.0).contains(&sample.probability) {
                return Err(ExposureError::InvalidProbability {
                    value: sample.probability,
                });
            }
            if zone.geometry.contains(sample.position) {
                p_inside += sample.probability;
            }
        }
        let p = p_inside.clamp(0.0, 1.0);
        if p > 0.0 {
            per_trip.push(TripExposureProbability {
                trip_id: trip.trip_id,
                exposure_probability: p,
            });
        }
        expected_count += p;
        variance += p * (1.0 - p);
        active_trips += 1;
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "jumlah trip aktif dalam satu taman nasional jauh di bawah 2^53"
    )]
    let max_possible = active_trips as f64;
    let std_dev = variance.sqrt();
    let margin = 1.96 * std_dev;
    let ci95_lower = (expected_count - margin).max(0.0);
    let ci95_upper = (expected_count + margin).min(max_possible);

    Ok(ExposedPosteriorSummary {
        zone_id: zone.zone_id.clone(),
        mode,
        expected_count,
        ci95_lower,
        ci95_upper,
        per_trip,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headcount_isolates_live_and_simulasi_and_computes_posterior_expectation() {
        let crater = LatLon::new(-0.3808, 100.4736).unwrap();
        let zone = OfficialZone::from_magma_recommendation(
            "z-marapi",
            "MAR",
            OperationalMode::Live,
            "MAGMA Indonesia, PVMBG",
            1_796_860_000,
            crater,
            "Dilarang memasuki radius 3 km dari pusat aktivitas (Kawah Verbeek).",
        );

        let inside_pt = LatLon::new(-0.3850, 100.4736).unwrap(); // ~467 m dari kawah
        let outside_pt = LatLon::new(-0.4300, 100.4736).unwrap(); // ~5.4 km dari kawah

        let snapshots = vec![
            PresenceSnapshot {
                trip_id: [0x01; 16],
                mode: OperationalMode::Live,
                position: inside_pt,
                sos: true,
                moving: false,
                off_trail: true,
            },
            // Baris SIMULASI di dalam radius tidak boleh terbaca oleh kueri LIVE
            PresenceSnapshot {
                trip_id: [0x02; 16],
                mode: OperationalMode::Simulasi,
                position: inside_pt,
                sos: true,
                moving: false,
                off_trail: false,
            },
            PresenceSnapshot {
                trip_id: [0x03; 16],
                mode: OperationalMode::Live,
                position: outside_pt,
                sos: false,
                moving: true,
                off_trail: false,
            },
        ];

        let hc = headcount(&zone, &snapshots, OperationalMode::Live).unwrap();
        assert_eq!(hc.total_inside, 1);
        assert_eq!(hc.sos_count, 1);
        assert_eq!(hc.stationary_count, 1);
        assert_eq!(hc.off_trail_count, 1);
        assert_eq!(hc.exposed_trip_ids, vec![[0x01; 16]]);

        let posteriors = vec![
            TripPosterior {
                trip_id: [0x01; 16],
                mode: OperationalMode::Live,
                samples: vec![
                    PosteriorPoint {
                        position: inside_pt,
                        probability: 0.8,
                    },
                    PosteriorPoint {
                        position: outside_pt,
                        probability: 0.2,
                    },
                ],
            },
            TripPosterior {
                trip_id: [0x03; 16],
                mode: OperationalMode::Live,
                samples: vec![
                    PosteriorPoint {
                        position: inside_pt,
                        probability: 0.25,
                    },
                    PosteriorPoint {
                        position: outside_pt,
                        probability: 0.75,
                    },
                ],
            },
        ];

        let summary = exposed_set(&zone, &posteriors, OperationalMode::Live).unwrap();
        assert!((summary.expected_count - 1.05).abs() < 1e-9);
        assert!(summary.ci95_lower <= summary.expected_count);
        assert!(summary.ci95_upper >= summary.expected_count);
    }
}
