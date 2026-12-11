//! Peringatan bertanda tangan (`SignedAlert`) — Pilar 3 diseminasi.
//!
//! Rencana (CLAUDE.md §6.2):
//! ```text
//! fields: alert_id, mode ("LIVE"|"SIMULASI"), source ("MAGMA Indonesia, PVMBG"),
//!         volcano_code, level_text (VERBATIM), recommendation_text (VERBATIM),
//!         magma_published_at, gfc_fetched_at, gfc_signed_at, ttl_secs, zone_ref
//! signature: Ed25519 atas encoding kanonik
//! ```
//! - `level_text` dan `recommendation_text` disalin **byte-for-byte** dari MAGMA;
//!   tidak boleh diubah satu karakter pun (CLAUDE.md §2.2).
//! - `mode` ikut ditandatangani sehingga peringatan SIMULASI tidak bisa dinaikkan ke LIVE.
//! - `received_at` diisi perangkat penerima dan BUKAN bagian tanda tangan.
//! - Format kanonik (protobuf deterministik vs JSON kanonik) diputuskan lewat ADR.
//!
//! Migrasi dari `backend-rust/src/ews/signed_alert.rs` (file lama kosong).
//! Peringatan bertanda tangan (`SignedAlert`) — Pilar 3 diseminasi (CLAUDE.md §6.2).
//!
//! `level_text` dan `recommendation_text` disalin byte-for-byte dari MAGMA
//! tanpa modifikasi satu karakter pun, dan `mode` ikut ditandatangani agar
//! peringatan SIMULASI tidak pernah bisa dinaikkan menjadi LIVE.

use serde::{Deserialize, Serialize};

use crate::cert::{ED25519_KEY_LEN, Ed25519Signer, verify_ed25519};
use crate::{TrustError, put_str_verbatim};

/// Mode operasional sistem: terpisah total antara LIVE dan SIMULASI (CLAUDE.md §2.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum AlertMode {
    Live,
    Simulasi,
}

impl AlertMode {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Live => "LIVE",
            Self::Simulasi => "SIMULASI",
        }
    }

    #[must_use]
    const fn tag(self) -> u8 {
        match self {
            Self::Live => 0x01,
            Self::Simulasi => 0x02,
        }
    }
}

/// Parameter pembuatan `SignedAlert` sebelum ditandatangani.
#[derive(Debug, Clone)]
pub struct UnsignedAlert {
    pub alert_id: String,
    pub mode: AlertMode,
    pub source: String,
    pub volcano_code: String,
    /// Teks level aktivitas resmi dari MAGMA (verbatim).
    pub level_text: String,
    /// Teks rekomendasi resmi dari MAGMA (verbatim).
    pub recommendation_text: String,
    pub magma_published_at: u64,
    pub gfc_fetched_at: u64,
    pub gfc_signed_at: u64,
    pub ttl_secs: u64,
    pub zone_ref: String,
}

/// Peringatan gunung api yang ditandatangani Ed25519.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedAlert {
    pub alert_id: String,
    pub mode: AlertMode,
    pub source: String,
    pub volcano_code: String,
    pub level_text: String,
    pub recommendation_text: String,
    pub magma_published_at: u64,
    pub gfc_fetched_at: u64,
    pub gfc_signed_at: u64,
    pub ttl_secs: u64,
    pub zone_ref: String,
    pub signature: Vec<u8>,
}

impl SignedAlert {
    /// Menandatangani `UnsignedAlert` tanpa mengubah `level_text` maupun
    /// `recommendation_text` sedikit pun.
    pub fn sign(signer: &Ed25519Signer, draft: UnsignedAlert) -> Result<Self, TrustError> {
        if draft.level_text.is_empty() || draft.recommendation_text.is_empty() {
            return Err(TrustError::EmptyAlertText);
        }
        let mut alert = Self {
            alert_id: draft.alert_id,
            mode: draft.mode,
            source: draft.source,
            volcano_code: draft.volcano_code,
            level_text: draft.level_text,
            recommendation_text: draft.recommendation_text,
            magma_published_at: draft.magma_published_at,
            gfc_fetched_at: draft.gfc_fetched_at,
            gfc_signed_at: draft.gfc_signed_at,
            ttl_secs: draft.ttl_secs,
            zone_ref: draft.zone_ref,
            signature: Vec::new(),
        };
        alert.signature = signer.sign(&alert.canonical_bytes())?;
        Ok(alert)
    }

    /// Encoding kanonik deterministik yang ditutup oleh tanda tangan Ed25519.
    #[must_use]
    pub fn canonical_bytes(&self) -> Vec<u8> {
        let mut buf = Vec::with_capacity(256);
        buf.extend_from_slice(b"GFC/v1/signed-alert");
        put_str_verbatim(&mut buf, &self.alert_id);
        buf.push(self.mode.tag());
        put_str_verbatim(&mut buf, &self.source);
        put_str_verbatim(&mut buf, &self.volcano_code);
        put_str_verbatim(&mut buf, &self.level_text);
        put_str_verbatim(&mut buf, &self.recommendation_text);
        buf.extend_from_slice(&self.magma_published_at.to_be_bytes());
        buf.extend_from_slice(&self.gfc_fetched_at.to_be_bytes());
        buf.extend_from_slice(&self.gfc_signed_at.to_be_bytes());
        buf.extend_from_slice(&self.ttl_secs.to_be_bytes());
        put_str_verbatim(&mut buf, &self.zone_ref);
        buf
    }

    /// Memverifikasi tanda tangan Ed25519, kesesuaian `mode`, dan TTL peringatan.
    pub fn verify(
        &self,
        signing_public_key: &[u8; ED25519_KEY_LEN],
        expected_mode: AlertMode,
        now_unix: u64,
    ) -> Result<(), TrustError> {
        if self.mode != expected_mode {
            return Err(TrustError::ModeMismatch {
                expected: expected_mode.as_str(),
                actual: self.mode.as_str(),
            });
        }
        let expires_at = self.gfc_signed_at.saturating_add(self.ttl_secs);
        if now_unix > expires_at {
            return Err(TrustError::Expired);
        }
        verify_ed25519(signing_public_key, &self.canonical_bytes(), &self.signature)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_draft(mode: AlertMode) -> UnsignedAlert {
        UnsignedAlert {
            alert_id: "alert-marapi-2026-001".to_owned(),
            mode,
            source: "MAGMA Indonesia, PVMBG".to_owned(),
            volcano_code: "MAR".to_owned(),
            level_text: "Level III (Siaga)".to_owned(),
            recommendation_text:
                "Masyarakat di sekitar Gunung Marapi dan pengunjung/wisatawan tidak diperbolehkan memasuki dan melakukan kegiatan di dalam wilayah radius 3 km dari pusat aktivitas (Kawah Verbeek)."
                    .to_owned(),
            magma_published_at: 1_796_860_000,
            gfc_fetched_at: 1_796_860_010,
            gfc_signed_at: 1_796_860_015,
            ttl_secs: 900,
            zone_ref: "marapi-radius-3km-v1".to_owned(),
        }
    }

    #[test]
    fn signed_alert_verifies_verbatim_and_rejects_tampering() {
        let signer = Ed25519Signer::from_seed([0x33; 32]).unwrap();
        let alert = SignedAlert::sign(&signer, sample_draft(AlertMode::Live)).unwrap();

        assert!(
            alert
                .verify(&signer.public_key(), AlertMode::Live, 1_796_860_500)
                .is_ok()
        );

        // Kedaluwarsa setelah TTL habis
        assert!(matches!(
            alert.verify(&signer.public_key(), AlertMode::Live, 1_796_860_916),
            Err(TrustError::Expired)
        ));

        // Ubah 1 karakter pada recommendation_text -> tanda tangan wajib ditolak
        let mut tampered_text = alert.clone();
        tampered_text.recommendation_text.push(' ');
        assert!(matches!(
            tampered_text.verify(&signer.public_key(), AlertMode::Live, 1_796_860_500),
            Err(TrustError::InvalidSignature)
        ));

        // Peringatan SIMULASI tidak bisa dinaikkan menjadi LIVE
        let mut sim_alert = SignedAlert::sign(&signer, sample_draft(AlertMode::Simulasi)).unwrap();
        assert!(matches!(
            sim_alert.verify(&signer.public_key(), AlertMode::Live, 1_796_860_500),
            Err(TrustError::ModeMismatch { .. })
        ));
        sim_alert.mode = AlertMode::Live;
        assert!(matches!(
            sim_alert.verify(&signer.public_key(), AlertMode::Live, 1_796_860_500),
            Err(TrustError::InvalidSignature)
        ));
    }
}
