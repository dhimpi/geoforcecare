//! # gfc-exposure — mesin keterpaparan (CLAUDE.md §6.4)
//!
//! Zona resmi dari rekomendasi MAGMA, indeks spasial kotak pembatas,
//! pengecekan keterpaparan rute saat booking, serta kalkulasi *headcount*
//! seketika dan ekspektasi keterpaparan berbasis distribusi posterior.
//! Tidak bergantung pada `gfc-ledger` (CLAUDE.md §4.1).

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod headcount;
pub mod route;
pub mod zone;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Mode operasional sistem: terpisah total antara LIVE dan SIMULASI (CLAUDE.md §2.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum OperationalMode {
    Live,
    Simulasi,
}

/// Titik koordinat geografis WGS84 (derajat desimal).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LatLon {
    pub lat: f64,
    pub lon: f64,
}

impl LatLon {
    /// Membuat koordinat setelah memvalidasi rentang lintang (`-90..=90`) dan bujur (`-180..=180`).
    ///
    /// # Errors
    /// [`ExposureError::InvalidCoordinate`] jika berada di luar rentang atau `NaN`.
    pub fn new(lat: f64, lon: f64) -> Result<Self, ExposureError> {
        if !lat.is_finite()
            || !lon.is_finite()
            || !(-90.0..=90.0).contains(&lat)
            || !(-180.0..=180.0).contains(&lon)
        {
            return Err(ExposureError::InvalidCoordinate { lat, lon });
        }
        Ok(Self { lat, lon })
    }
}

/// Kesalahan validasi atau perhitungan pada mesin keterpaparan.
#[derive(Debug, Error)]
pub enum ExposureError {
    #[error("koordinat tidak valid: lat={lat}, lon={lon}")]
    InvalidCoordinate { lat: f64, lon: f64 },

    #[error("rute pendakian memerlukan minimal 2 titik koordinat")]
    EmptyRoute,

    #[error("probabilitas posterior tidak valid ({value}); harus berada dalam 0.0..=1.0")]
    InvalidProbability { value: f64 },

    #[error("perbedaan mode operasional antara zona dan kueri")]
    ModeMismatch,
}

/// Jarak permukaan bumi antara dua titik dalam meter (rumus Haversine).
#[must_use]
pub fn haversine_meters(a: LatLon, b: LatLon) -> f64 {
    const EARTH_RADIUS_M: f64 = 6_371_000.0;
    let lat1 = a.lat.to_radians();
    let lon1 = a.lon.to_radians();
    let lat2 = b.lat.to_radians();
    let lon2 = b.lon.to_radians();

    let dlat = lat2 - lat1;
    let dlon = lon2 - lon1;
    let sin_dlat = (dlat * 0.5).sin();
    let sin_dlon = (dlon * 0.5).sin();
    let h = sin_dlat * sin_dlat + lat1.cos() * lat2.cos() * sin_dlon * sin_dlon;
    let c = 2.0 * h.clamp(0.0, 1.0).sqrt().asin();
    EARTH_RADIUS_M * c
}

/// Azimuth awal (bearing kompas `0.0..360.0` derajat searah jarum jam dari Utara)
/// dari titik `origin` menuju titik `target`.
#[must_use]
pub fn bearing_degrees(origin: LatLon, target: LatLon) -> f64 {
    let lat1 = origin.lat.to_radians();
    let lat2 = target.lat.to_radians();
    let dlon = (target.lon - origin.lon).to_radians();

    let y = dlon.sin() * lat2.cos();
    let x = lat1.cos() * lat2.sin() - lat1.sin() * lat2.cos() * dlon.cos();
    (y.atan2(x).to_degrees() + 360.0) % 360.0
}
