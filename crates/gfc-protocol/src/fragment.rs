//! Pemecahan dan perakitan ulang payload EWS 77 byte menjadi 7 fragmen BLE 11 byte.

use crate::ProtocolError;

/// Panjang total payload EWS sebelum dipecah (77 byte).
pub const EWS_PAYLOAD_LEN: usize = 77;

/// Panjang tiap fragmen BLE untuk payload EWS (11 byte).
pub const EWS_FRAGMENT_LEN: usize = 11;

/// Jumlah fragmen BLE per payload EWS (7 fragmen).
pub const EWS_FRAGMENT_COUNT: usize = 7;

/// Memecah payload EWS 77 byte menjadi 7 fragmen BLE masing-masing 11 byte.
///
/// # Errors
/// Mengembalikan [`ProtocolError::InvalidLength`] apabila panjang `payload` bukan 77 byte.
pub fn split_ews_payload(
    payload: &[u8],
) -> Result<[[u8; EWS_FRAGMENT_LEN]; EWS_FRAGMENT_COUNT], ProtocolError> {
    if payload.len() != EWS_PAYLOAD_LEN {
        return Err(ProtocolError::InvalidLength {
            expected: EWS_PAYLOAD_LEN,
            actual: payload.len(),
        });
    }
    let mut fragments = [[0u8; EWS_FRAGMENT_LEN]; EWS_FRAGMENT_COUNT];
    for (idx, chunk) in payload.as_chunks::<EWS_FRAGMENT_LEN>().0.iter().enumerate() {
        fragments[idx].copy_from_slice(chunk);
    }
    Ok(fragments)
}

/// Merakit ulang 7 fragmen BLE masing-masing 11 byte menjadi payload EWS 77 byte.
#[must_use]
pub fn reassemble_ews_payload(
    fragments: &[[u8; EWS_FRAGMENT_LEN]; EWS_FRAGMENT_COUNT],
) -> [u8; EWS_PAYLOAD_LEN] {
    let mut payload = [0u8; EWS_PAYLOAD_LEN];
    for (idx, frag) in fragments.iter().enumerate() {
        let start = idx * EWS_FRAGMENT_LEN;
        payload[start..start + EWS_FRAGMENT_LEN].copy_from_slice(frag);
    }
    payload
}

/// Memvalidasi slice fragmen dinamis (harus 7 fragmen x 11 byte) lalu merakitnya
/// menjadi payload EWS 77 byte.
///
/// # Errors
/// Mengembalikan [`ProtocolError::InvalidLength`] apabila jumlah fragmen bukan 7
/// atau ada fragmen yang panjangnya bukan 11 byte.
pub fn reassemble_ews_fragments<T: AsRef<[u8]>>(
    fragments: &[T],
) -> Result<[u8; EWS_PAYLOAD_LEN], ProtocolError> {
    if fragments.len() != EWS_FRAGMENT_COUNT {
        return Err(ProtocolError::InvalidLength {
            expected: EWS_FRAGMENT_COUNT,
            actual: fragments.len(),
        });
    }
    let mut fixed_frags = [[0u8; EWS_FRAGMENT_LEN]; EWS_FRAGMENT_COUNT];
    for (idx, frag) in fragments.iter().enumerate() {
        let bytes = frag.as_ref();
        if bytes.len() != EWS_FRAGMENT_LEN {
            return Err(ProtocolError::InvalidLength {
                expected: EWS_FRAGMENT_LEN,
                actual: bytes.len(),
            });
        }
        fixed_frags[idx].copy_from_slice(bytes);
    }
    Ok(reassemble_ews_payload(&fixed_frags))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_77_bytes_into_7_fragments_of_11_bytes() {
        let mut payload = [0u8; EWS_PAYLOAD_LEN];
        for (i, b) in payload.iter_mut().enumerate() {
            *b = u8::try_from(i).unwrap();
        }
        let fragments = split_ews_payload(&payload).unwrap();
        assert_eq!(fragments.len(), EWS_FRAGMENT_COUNT);
        assert_eq!(fragments[0], [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
        assert_eq!(fragments[6], [66, 67, 68, 69, 70, 71, 72, 73, 74, 75, 76]);
    }

    #[test]
    fn rejects_payload_with_wrong_length() {
        assert_eq!(
            split_ews_payload(&[0u8; 76]),
            Err(ProtocolError::InvalidLength {
                expected: 77,
                actual: 76,
            })
        );
        assert_eq!(
            split_ews_payload(&[0u8; 78]),
            Err(ProtocolError::InvalidLength {
                expected: 77,
                actual: 78,
            })
        );
    }

    #[test]
    fn reassembles_7_fragments_back_to_77_bytes_and_rejects_invalid_shapes() {
        let mut original = [0u8; EWS_PAYLOAD_LEN];
        for (i, b) in original.iter_mut().enumerate() {
            *b = u8::try_from(i).unwrap();
        }
        let fragments = split_ews_payload(&original).unwrap();
        assert_eq!(reassemble_ews_payload(&fragments), original);
        assert_eq!(reassemble_ews_fragments(&fragments).unwrap(), original);

        let too_few = &fragments[..6];
        assert_eq!(
            reassemble_ews_fragments(too_few),
            Err(ProtocolError::InvalidLength {
                expected: 7,
                actual: 6,
            })
        );

        let mut bad_frag_len: std::vec::Vec<std::vec::Vec<u8>> =
            fragments.iter().map(|f| f.to_vec()).collect();
        bad_frag_len[3].pop();
        assert_eq!(
            reassemble_ews_fragments(&bad_frag_len),
            Err(ProtocolError::InvalidLength {
                expected: 11,
                actual: 10,
            })
        );
    }
}
