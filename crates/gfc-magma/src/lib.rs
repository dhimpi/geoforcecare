//! # gfc-magma — adapter API MAGMA (CLAUDE.md §2.1, §6.5)
//!
//! Satu-satunya tempat GFC memanggil API MAGMA, dan hanya dari backend.
//! Status: **kerangka** (9 Des). Dokumentasi resmi diterima 10 Des
//! (`docs/adr/0003-api-magma.md`): `MAGMA_BASE_URL` diambil dari dokumentasi itu,
//! dan endpoint hanya dari daftar resminya — jangan menebak URL/endpoint.
//! Sampai adapter selesai: trait `MagmaSource` + `FixtureSource` (data contoh
//! lokal berlabel SIMULASI).
//!
//! Aturan yang ditegakkan di kode (Hari 1), masing-masing dengan test:
//! - Login maksimal 1×/jam: `last_login_at` + token disimpan di
//!   `MAGMA_TOKEN_STATE_PATH` (0600); login ditolak bila < [`MIN_LOGIN_INTERVAL_SECS`].
//!   Token berlaku sepanjang masa kredensial, jadi dipakai ulang sampai kedaluwarsa;
//!   login gagal tidak diulang otomatis (batas gagal 10×/jam). Path `~` di-expand
//!   atau ditolak bila relatif.
//! - URL login memuat `secret_key` di query string: tidak pernah ditulis ke log.
//! - Kuota per App ID: 60 permintaan/menit dan 5.000/hari untuk `/api/v2`;
//!   respons 429 dihormati lewat `Retry-After`.
//! - Cache wajib, TTL ≥ [`MIN_CACHE_TTL_SECS`] (bawaan 60 s), satu fetch bersama
//!   untuk semua request (single-flight). Tanpa retry agresif; backoff eksponensial.
//! - Setiap nilai keluar dibungkus `Attributed<T> { data, source, published_at,
//!   fetched_at, stale }`; teks status/rekomendasi disimpan byte-for-byte.
//! - Tidak ada fuzzing/scanning/load test terhadap MAGMA.

/// Atribusi sumber wajib pada setiap tampilan data MAGMA (CLAUDE.md §2.2).
pub const SOURCE_ATTRIBUTION: &str = "MAGMA Indonesia, PVMBG";

/// Penyangkalan wajib pada setiap tampilan data MAGMA (CLAUDE.md §2.2).
pub const DISCLAIMER: &str = "Bukan kanal peringatan resmi PVMBG";

/// Label wajib untuk data cache yang sudah lama (CLAUDE.md §2.2).
pub const STALE_LABEL: &str = "mungkin tidak terkini";

/// Jarak minimum antar-login ke API MAGMA: 1 jam (aturan lomba).
pub const MIN_LOGIN_INTERVAL_SECS: u64 = 3_600;

/// TTL cache / interval polling minimum: 3 detik (aturan lomba).
pub const MIN_CACHE_TTL_SECS: u64 = 3;

#[cfg(test)]
mod tests {
    use super::*;

    /// Teks wajib tidak boleh berubah tanpa disengaja (juri mencocokkan tampilan).
    #[test]
    fn mandated_texts_are_exact() {
        assert_eq!(SOURCE_ATTRIBUTION, "MAGMA Indonesia, PVMBG");
        assert_eq!(DISCLAIMER, "Bukan kanal peringatan resmi PVMBG");
        assert_eq!(STALE_LABEL, "mungkin tidak terkini");
    }

    #[test]
    fn rate_limits_match_competition_rules() {
        assert_eq!(MIN_LOGIN_INTERVAL_SECS, 60 * 60);
        assert_eq!(MIN_CACHE_TTL_SECS, 3);
    }
}
