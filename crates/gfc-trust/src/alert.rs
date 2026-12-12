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

/// Versi payload EWS ringkas (ADR-0005).
pub const EWS_COMPACT_VERSION: u8 = 0x01;
/// Panjang header payload EWS ringkas.
pub const EWS_COMPACT_HEADER_LEN: usize = 13;
/// Panjang tanda tangan Ed25519 pada payload ringkas.
pub const EWS_ED25519_SIG_LEN: usize = 64;
/// Panjang total payload EWS 77 byte (header + tanda tangan).
pub const EWS_COMPACT_PAYLOAD_LEN: usize = EWS_COMPACT_HEADER_LEN + EWS_ED25519_SIG_LEN;

const EWS_COMPACT_DOMAIN: &[u8] = b"GFC/v1/ews-compact";

/// Header ringkas 13 byte yang ditandatangani otoritas (ADR-0005).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EwsCompactHeader {
    /// Mode peringatan (ikut ditandatangani).
    pub mode: AlertMode,
    /// Tiga byte ASCII huruf besar/angka, mis. `MAR`.
    pub volcano_code: [u8; 3],
    /// `SHA-256(canonical_bytes)[..8]` dari `SignedAlert`.
    pub alert_ref: [u8; 8],
}

impl EwsCompactHeader {
    /// Serialisasi header 13 byte.
    #[must_use]
    pub fn to_bytes(self) -> [u8; EWS_COMPACT_HEADER_LEN] {
        let mut out = [0u8; EWS_COMPACT_HEADER_LEN];
        out[0] = EWS_COMPACT_VERSION;
        out[1] = self.mode.tag();
        out[2..5].copy_from_slice(&self.volcano_code);
        out[5..13].copy_from_slice(&self.alert_ref);
        out
    }

    /// Parse header 13 byte, memvalidasi versi dan tag mode.
    ///
    /// # Errors
    /// `invalid_key_material` bila versi atau tag mode tidak dikenal.
    pub fn from_bytes(bytes: &[u8; EWS_COMPACT_HEADER_LEN]) -> Result<Self, TrustError> {
        if bytes[0] != EWS_COMPACT_VERSION {
            return Err(TrustError::InvalidKeyMaterial("ews compact version"));
        }
        let mode = match bytes[1] {
            0x01 => AlertMode::Live,
            0x02 => AlertMode::Simulasi,
            _ => return Err(TrustError::InvalidKeyMaterial("ews compact mode tag")),
        };
        let mut volcano_code = [0u8; 3];
        volcano_code.copy_from_slice(&bytes[2..5]);
        let mut alert_ref = [0u8; 8];
        alert_ref.copy_from_slice(&bytes[5..13]);
        Ok(Self {
            mode,
            volcano_code,
            alert_ref,
        })
    }
}

/// Validasi kode gunung menjadi 3 byte ASCII huruf besar/angka.
fn volcano_code_bytes(code: &str) -> Result<[u8; 3], TrustError> {
    let bytes = code.as_bytes();
    if bytes.len() == 3
        && bytes
            .iter()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
    {
        let mut out = [0u8; 3];
        out.copy_from_slice(bytes);
        Ok(out)
    } else {
        Err(TrustError::InvalidVolcanoCode)
    }
}

impl SignedAlert {
    /// Menurunkan header ringkas yang mengikat konten (ADR-0005).
    ///
    /// # Errors
    /// `invalid_volcano_code` bila `volcano_code` bukan 3 byte ASCII besar/angka.
    pub fn ews_compact_header(&self) -> Result<EwsCompactHeader, TrustError> {
        let digest = crate::sha256_bytes(&self.canonical_bytes());
        let mut alert_ref = [0u8; 8];
        alert_ref.copy_from_slice(&digest[..8]);
        Ok(EwsCompactHeader {
            mode: self.mode,
            volcano_code: volcano_code_bytes(&self.volcano_code)?,
            alert_ref,
        })
    }

    /// Membangun payload EWS 77 byte = header 13 byte ||
    /// `Ed25519(signer)` atas `b"GFC/v1/ews-compact" || header`.
    ///
    /// # Errors
    /// `invalid_volcano_code` atau kegagalan penandatanganan Ed25519.
    pub fn ews_payload(
        &self,
        signer: &Ed25519Signer,
    ) -> Result<[u8; EWS_COMPACT_PAYLOAD_LEN], TrustError> {
        let header = self.ews_compact_header()?.to_bytes();
        let mut message = Vec::with_capacity(EWS_COMPACT_DOMAIN.len() + EWS_COMPACT_HEADER_LEN);
        message.extend_from_slice(EWS_COMPACT_DOMAIN);
        message.extend_from_slice(&header);
        let signature = signer.sign(&message)?;
        let signature: [u8; EWS_ED25519_SIG_LEN] = signature
            .as_slice()
            .try_into()
            .map_err(|_| TrustError::InvalidSignature)?;
        let mut payload = [0u8; EWS_COMPACT_PAYLOAD_LEN];
        payload[..EWS_COMPACT_HEADER_LEN].copy_from_slice(&header);
        payload[EWS_COMPACT_HEADER_LEN..].copy_from_slice(&signature);
        Ok(payload)
    }
}

/// Memverifikasi payload EWS 77 byte terhadap kunci otoritas dan mengembalikan
/// header ringkas. Tanda tangan menutup domain + header (ADR-0005).
///
/// # Errors
/// `invalid_key_material` untuk versi/tag mode tak dikenal, atau
/// `invalid_signature` bila tanda tangan tidak sah.
pub fn verify_ews_payload(
    payload: &[u8; EWS_COMPACT_PAYLOAD_LEN],
    authority_public_key: &[u8; ED25519_KEY_LEN],
) -> Result<EwsCompactHeader, TrustError> {
    let mut header_bytes = [0u8; EWS_COMPACT_HEADER_LEN];
    header_bytes.copy_from_slice(&payload[..EWS_COMPACT_HEADER_LEN]);
    let header = EwsCompactHeader::from_bytes(&header_bytes)?;
    let mut message = Vec::with_capacity(EWS_COMPACT_DOMAIN.len() + EWS_COMPACT_HEADER_LEN);
    message.extend_from_slice(EWS_COMPACT_DOMAIN);
    message.extend_from_slice(&header_bytes);
    verify_ed25519(
        authority_public_key,
        &message,
        &payload[EWS_COMPACT_HEADER_LEN..],
    )?;
    Ok(header)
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

    #[test]
    fn ews_compact_payload_binds_content_and_rejects_tampering() {
        use sha2::{Digest, Sha256};

        let signer = Ed25519Signer::from_seed([0x44; 32]).unwrap();
        let alert = SignedAlert::sign(&signer, sample_draft(AlertMode::Live)).unwrap();

        let payload = alert.ews_payload(&signer).unwrap();
        assert_eq!(payload.len(), EWS_COMPACT_PAYLOAD_LEN);

        let header = verify_ews_payload(&payload, &signer.public_key()).unwrap();
        assert_eq!(header.mode, AlertMode::Live);
        assert_eq!(&header.volcano_code, b"MAR");
        let digest = Sha256::digest(alert.canonical_bytes());
        assert_eq!(&header.alert_ref[..], &digest[..8]);

        // Mengubah byte mode pada header memutus tanda tangan.
        let mut tampered_mode = payload;
        tampered_mode[1] = AlertMode::Simulasi.tag();
        assert!(matches!(
            verify_ews_payload(&tampered_mode, &signer.public_key()),
            Err(TrustError::InvalidSignature)
        ));

        // Mengubah tanda tangan ditolak.
        let mut tampered_sig = payload;
        tampered_sig[EWS_COMPACT_PAYLOAD_LEN - 1] ^= 0x01;
        assert!(matches!(
            verify_ews_payload(&tampered_sig, &signer.public_key()),
            Err(TrustError::InvalidSignature)
        ));

        // Kunci otoritas lain ditolak.
        let other = Ed25519Signer::from_seed([0x55; 32]).unwrap();
        assert!(matches!(
            verify_ews_payload(&payload, &other.public_key()),
            Err(TrustError::InvalidSignature)
        ));
    }

    #[test]
    fn ews_compact_header_rejects_malformed_volcano_code() {
        let signer = Ed25519Signer::from_seed([0x66; 32]).unwrap();
        let mut draft = sample_draft(AlertMode::Live);
        draft.volcano_code = "marapi".to_owned();
        let alert = SignedAlert::sign(&signer, draft).unwrap();
        assert!(matches!(
            alert.ews_compact_header(),
            Err(TrustError::InvalidVolcanoCode)
        ));
    }
}
