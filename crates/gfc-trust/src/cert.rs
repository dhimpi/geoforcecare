//! Kunci wilayah & sertifikat perangkat.
//!
//! Rencana (CLAUDE.md §6.2): kunci wilayah Ed25519 per taman nasional,
//! disertifikasi kunci akar. Ponsel membuat key pair ECDSA P-256 di Android
//! Keystore; public key didaftarkan saat aktivasi; server menerbitkan
//! sertifikat ringkas yang ditandatangani kunci wilayah.
//! Kunci akar Ed25519, kunci wilayah per taman nasional, dan sertifikat
//! perangkat ECDSA P-256 (Android Keystore).

use std::fs;
use std::path::Path;

use aws_lc_rs::signature::{
    ECDSA_P256_SHA256_ASN1, ED25519, Ed25519KeyPair, KeyPair, VerificationAlgorithm,
};
use serde::{Deserialize, Serialize};
use subtle::ConstantTimeEq;
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

use crate::{TrustError, put_len_prefixed, put_str_verbatim};

/// Panjang kunci publik dan seed Ed25519 (32 byte).
pub const ED25519_KEY_LEN: usize = 32;
/// Panjang tanda tangan Ed25519 (64 byte).
pub const ED25519_SIG_LEN: usize = 64;
/// Panjang titik publik P-256 tak terkompresi SEC1 (`0x04 || X || Y`).
pub const P256_UNCOMPRESSED_LEN: usize = 65;
/// Panjang SubjectPublicKeyInfo (SPKI) DER standar untuk P-256.
const P256_SPKI_LEN: usize = 91;
const P256_SPKI_HEADER: [u8; 26] = [
    0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a,
    0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
];

/// Pasangan kunci penandatangan Ed25519 dengan pembersihan memori otomatis.
#[derive(Zeroize, ZeroizeOnDrop)]
pub struct Ed25519Signer {
    seed: [u8; ED25519_KEY_LEN],
    #[zeroize(skip)]
    public_key: [u8; ED25519_KEY_LEN],
}

impl Ed25519Signer {
    /// Membentuk penandatangan dari 32-byte seed mentah.
    pub fn from_seed(seed: [u8; ED25519_KEY_LEN]) -> Result<Self, TrustError> {
        let kp = Ed25519KeyPair::from_seed_unchecked(&seed)
            .map_err(|_| TrustError::InvalidKeyMaterial("seed Ed25519 ditolak"))?;
        let mut public_key = [0u8; ED25519_KEY_LEN];
        public_key.copy_from_slice(kp.public_key().as_ref());
        Ok(Self { seed, public_key })
    }

    /// Memuat kunci penandatangan dari berkas eksternal (mendukung 32-byte raw
    /// seed atau 64-byte hex string di luar repo).
    pub fn from_key_file(path: impl AsRef<Path>) -> Result<Self, TrustError> {
        let raw = Zeroizing::new(fs::read(path)?);
        let trimmed = trim_ascii_whitespace(&raw);
        let mut seed = [0u8; ED25519_KEY_LEN];

        if trimmed.len() == ED25519_KEY_LEN {
            seed.copy_from_slice(trimmed);
        } else if trimmed.len() == ED25519_KEY_LEN * 2 {
            decode_hex_32(trimmed, &mut seed)?;
        } else {
            return Err(TrustError::InvalidKeyMaterial(
                "file kunci harus berisi 32-byte binary seed atau 64-char hex",
            ));
        }

        let signer = Self::from_seed(seed);
        seed.zeroize();
        signer
    }

    /// Kunci publik Ed25519 32-byte.
    #[must_use]
    pub const fn public_key(&self) -> [u8; ED25519_KEY_LEN] {
        self.public_key
    }

    /// Menandatangani pesan dengan Ed25519.
    pub fn sign(&self, message: &[u8]) -> Result<Vec<u8>, TrustError> {
        let kp = Ed25519KeyPair::from_seed_unchecked(&self.seed)
            .map_err(|_| TrustError::InvalidKeyMaterial("seed Ed25519 tidak valid"))?;
        Ok(kp.sign(message).as_ref().to_vec())
    }
}

/// Memverifikasi tanda tangan Ed25519 dengan kunci publik 32-byte.
pub fn verify_ed25519(
    public_key: &[u8; ED25519_KEY_LEN],
    message: &[u8],
    signature: &[u8],
) -> Result<(), TrustError> {
    if signature.len() != ED25519_SIG_LEN {
        return Err(TrustError::InvalidSignature);
    }
    ED25519
        .verify_sig(public_key, message, signature)
        .map_err(|_| TrustError::InvalidSignature)
}

/// Sertifikat kunci wilayah (taman nasional) yang ditandatangani kunci akar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegionKeyCert {
    pub region_id: String,
    pub region_public_key: [u8; ED25519_KEY_LEN],
    pub issued_at: u64,
    pub expires_at: u64,
    pub root_signature: Vec<u8>,
}

impl RegionKeyCert {
    /// Menerbitkan sertifikat wilayah yang ditandatangani kunci akar.
    pub fn issue(
        root_signer: &Ed25519Signer,
        region_id: impl Into<String>,
        region_public_key: [u8; ED25519_KEY_LEN],
        issued_at: u64,
        expires_at: u64,
    ) -> Result<Self, TrustError> {
        let mut cert = Self {
            region_id: region_id.into(),
            region_public_key,
            issued_at,
            expires_at,
            root_signature: Vec::new(),
        };
        cert.root_signature = root_signer.sign(&cert.canonical_bytes())?;
        Ok(cert)
    }

    /// Encoding kanonik deterministik sebelum penandatanganan.
    #[must_use]
    pub fn canonical_bytes(&self) -> Vec<u8> {
        let mut buf = Vec::with_capacity(96);
        buf.extend_from_slice(b"GFC/v1/region-cert");
        put_str_verbatim(&mut buf, &self.region_id);
        buf.extend_from_slice(&self.region_public_key);
        buf.extend_from_slice(&self.issued_at.to_be_bytes());
        buf.extend_from_slice(&self.expires_at.to_be_bytes());
        buf
    }

    /// Memverifikasi tanda tangan kunci akar dan masa berlaku sertifikat wilayah.
    pub fn verify(
        &self,
        root_public_key: &[u8; ED25519_KEY_LEN],
        now_unix: u64,
    ) -> Result<(), TrustError> {
        if now_unix < self.issued_at {
            return Err(TrustError::NotYetValid);
        }
        if now_unix > self.expires_at {
            return Err(TrustError::Expired);
        }
        verify_ed25519(
            root_public_key,
            &self.canonical_bytes(),
            &self.root_signature,
        )
    }
}

/// Sertifikat perangkat ringkas yang mengikat kunci publik ECDSA P-256
/// Android Keystore ke `device_id` dan ditandatangani kunci wilayah.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceCert {
    pub device_id: [u8; 16],
    pub region_id: String,
    /// Titik publik P-256 SEC1 tak terkompresi (65 byte) atau SPKI DER (91 byte).
    pub device_p256_public_key: Vec<u8>,
    pub issued_at: u64,
    pub expires_at: u64,
    pub region_signature: Vec<u8>,
}

impl DeviceCert {
    /// Menerbitkan sertifikat perangkat yang ditandatangani kunci wilayah.
    pub fn issue(
        region_signer: &Ed25519Signer,
        device_id: [u8; 16],
        region_id: impl Into<String>,
        device_p256_public_key: Vec<u8>,
        issued_at: u64,
        expires_at: u64,
    ) -> Result<Self, TrustError> {
        let normalized_pk = extract_p256_uncompressed_point(&device_p256_public_key)?.to_vec();
        let mut cert = Self {
            device_id,
            region_id: region_id.into(),
            device_p256_public_key: normalized_pk,
            issued_at,
            expires_at,
            region_signature: Vec::new(),
        };
        cert.region_signature = region_signer.sign(&cert.canonical_bytes())?;
        Ok(cert)
    }

    /// Encoding kanonik deterministik sebelum penandatanganan.
    #[must_use]
    pub fn canonical_bytes(&self) -> Vec<u8> {
        let mut buf = Vec::with_capacity(140);
        buf.extend_from_slice(b"GFC/v1/device-cert");
        buf.extend_from_slice(&self.device_id);
        put_str_verbatim(&mut buf, &self.region_id);
        put_len_prefixed(&mut buf, &self.device_p256_public_key);
        buf.extend_from_slice(&self.issued_at.to_be_bytes());
        buf.extend_from_slice(&self.expires_at.to_be_bytes());
        buf
    }

    /// Memverifikasi rantai kepercayaan penuh: Root -> Region -> DeviceCert.
    pub fn verify_chain(
        &self,
        root_public_key: &[u8; ED25519_KEY_LEN],
        region_cert: &RegionKeyCert,
        now_unix: u64,
    ) -> Result<(), TrustError> {
        region_cert.verify(root_public_key, now_unix)?;
        if self.region_id != region_cert.region_id {
            return Err(TrustError::RegionMismatch);
        }
        if now_unix < self.issued_at {
            return Err(TrustError::NotYetValid);
        }
        if now_unix > self.expires_at {
            return Err(TrustError::Expired);
        }
        let _ = extract_p256_uncompressed_point(&self.device_p256_public_key)?;
        verify_ed25519(
            &region_cert.region_public_key,
            &self.canonical_bytes(),
            &self.region_signature,
        )
    }

    /// Memverifikasi tanda tangan ECDSA P-256 (SHA-256 ASN.1 DER) dari perangkat
    /// atas payload/batch observasi.
    pub fn verify_device_signature(
        &self,
        message: &[u8],
        asn1_der_signature: &[u8],
    ) -> Result<(), TrustError> {
        let point = extract_p256_uncompressed_point(&self.device_p256_public_key)?;
        ECDSA_P256_SHA256_ASN1
            .verify_sig(point, message, asn1_der_signature)
            .map_err(|_| TrustError::InvalidSignature)
    }
}

/// Mengekstrak titik SEC1 tak terkompresi 65-byte dari raw point atau SPKI DER.
pub fn extract_p256_uncompressed_point(key_bytes: &[u8]) -> Result<&[u8], TrustError> {
    if key_bytes.len() == P256_UNCOMPRESSED_LEN && key_bytes.first() == Some(&0x04) {
        return Ok(key_bytes);
    }
    if key_bytes.len() == P256_SPKI_LEN {
        let (header, point) = key_bytes.split_at(P256_SPKI_HEADER.len());
        if bool::from(header.ct_eq(&P256_SPKI_HEADER)) && point.first() == Some(&0x04) {
            return Ok(point);
        }
    }
    Err(TrustError::InvalidKeyMaterial(
        "kunci publik P-256 harus berupa SEC1 65-byte atau SPKI DER 91-byte",
    ))
}

fn trim_ascii_whitespace(mut data: &[u8]) -> &[u8] {
    while let Some((first, rest)) = data.split_first() {
        if first.is_ascii_whitespace() {
            data = rest;
        } else {
            break;
        }
    }
    while let Some((last, rest)) = data.split_last() {
        if last.is_ascii_whitespace() {
            data = rest;
        } else {
            break;
        }
    }
    data
}

fn decode_hex_32(hex: &[u8], out: &mut [u8; 32]) -> Result<(), TrustError> {
    if hex.len() != 64 {
        return Err(TrustError::InvalidKeyMaterial(
            "panjang hex bukan 64 karakter",
        ));
    }
    for (idx, chunk) in hex.as_chunks::<2>().0.iter().enumerate() {
        let hi = hex_nibble(chunk[0])?;
        let lo = hex_nibble(chunk[1])?;
        if let Some(slot) = out.get_mut(idx) {
            *slot = (hi << 4) | lo;
        }
    }
    Ok(())
}

const fn hex_nibble(b: u8) -> Result<u8, TrustError> {
    match b {
        b'0'..=b'9' => Ok(b - b'0'),
        b'a'..=b'f' => Ok(b - b'a' + 10),
        b'A'..=b'F' => Ok(b - b'A' + 10),
        _ => Err(TrustError::InvalidKeyMaterial("karakter hex tidak valid")),
    }
}

/// Pembantu pengujian untuk membuat pasangan kunci dan tanda tangan ECDSA P-256
/// tanpa mengekspos dependensi `aws-lc-rs` ke crate hilir.
#[cfg(feature = "test-util")]
pub struct P256TestSigner {
    key_pair: aws_lc_rs::signature::EcdsaKeyPair,
}

#[cfg(feature = "test-util")]
impl core::fmt::Debug for P256TestSigner {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("P256TestSigner").finish_non_exhaustive()
    }
}

#[cfg(feature = "test-util")]
impl P256TestSigner {
    /// Menghasilkan pasangan kunci ECDSA P-256 acak untuk pengujian.
    ///
    /// # Errors
    /// [`TrustError::InvalidKeyMaterial`] jika pembuatan kunci gagal.
    pub fn generate() -> Result<Self, TrustError> {
        let key_pair = aws_lc_rs::signature::EcdsaKeyPair::generate(
            &aws_lc_rs::signature::ECDSA_P256_SHA256_ASN1_SIGNING,
        )
        .map_err(|_| TrustError::InvalidKeyMaterial("gagal membuat kunci uji P-256"))?;
        Ok(Self { key_pair })
    }

    /// Kunci publik P-256 SEC1 tak terkompresi (65 byte).
    #[must_use]
    pub fn public_key_bytes(&self) -> Vec<u8> {
        self.key_pair.public_key().as_ref().to_vec()
    }

    /// Menandatangani pesan dengan ECDSA P-256 SHA-256 ASN.1 DER.
    ///
    /// # Errors
    /// [`TrustError::InvalidSignature`] jika penandatanganan gagal.
    pub fn sign(&self, message: &[u8]) -> Result<Vec<u8>, TrustError> {
        let rng = aws_lc_rs::rand::SystemRandom::new();
        self.key_pair
            .sign(&rng, message)
            .map(|sig| sig.as_ref().to_vec())
            .map_err(|_| TrustError::InvalidSignature)
    }
}

#[cfg(test)]
mod tests {
    use aws_lc_rs::rand::SystemRandom;
    use aws_lc_rs::signature::{ECDSA_P256_SHA256_ASN1_SIGNING, EcdsaKeyPair};

    use super::*;

    #[test]
    fn cert_chain_and_device_ecdsa_p256_verify() {
        let root = Ed25519Signer::from_seed([0x11; 32]).unwrap();
        let region = Ed25519Signer::from_seed([0x22; 32]).unwrap();

        let region_cert = RegionKeyCert::issue(
            &root,
            "tn-kerinci-seblat",
            region.public_key(),
            1_000,
            2_000,
        )
        .unwrap();

        let p256_kp = EcdsaKeyPair::generate(&ECDSA_P256_SHA256_ASN1_SIGNING).unwrap();
        let device_id = [0xAA; 16];
        let device_cert = DeviceCert::issue(
            &region,
            device_id,
            "tn-kerinci-seblat",
            p256_kp.public_key().as_ref().to_vec(),
            1_100,
            1_900,
        )
        .unwrap();

        assert!(
            device_cert
                .verify_chain(&root.public_key(), &region_cert, 1_500)
                .is_ok()
        );
        assert!(matches!(
            device_cert.verify_chain(&root.public_key(), &region_cert, 1_950),
            Err(TrustError::Expired)
        ));

        let rng = SystemRandom::new();
        let batch_hash = b"batch-hash-sha256-payload";
        let sig = p256_kp.sign(&rng, batch_hash).unwrap();
        assert!(
            device_cert
                .verify_device_signature(batch_hash, sig.as_ref())
                .is_ok()
        );
        assert!(
            device_cert
                .verify_device_signature(b"tampered", sig.as_ref())
                .is_err()
        );
    }

    #[test]
    fn loads_hex_seed_from_external_file() {
        let dir = tempfile::tempdir().unwrap();
        let key_path = dir.path().join("root_ed25519.key");
        let hex_seed = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef\n";
        fs::write(&key_path, hex_seed).unwrap();

        let loaded = Ed25519Signer::from_key_file(&key_path).unwrap();
        let sig = loaded.sign(b"hello").unwrap();
        assert!(verify_ed25519(&loaded.public_key(), b"hello", &sig).is_ok());
    }
}
