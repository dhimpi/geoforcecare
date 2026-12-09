//! BLE wrapper: Manufacturer Specific Data AD structure (AD type 0xFF)
//! carrying the 13-byte beacon (CLAUDE.md §6.1).
//!
//! ```text
//! len(1) = 16 ‖ type(1) = 0xFF ‖ company ID (2, little-endian) ‖ beacon(13)  = 17 bytes
//! ```
//! 17 bytes fit the 31-byte legacy advertising payload. Company ID 0xFFFF is
//! the Bluetooth SIG value reserved for testing; production needs an official
//! 16-bit UUID from the Bluetooth SIG (roadmap).
//!
//! On Android, `AdvertiseData.Builder.addManufacturerData(0xFFFF, beacon)`
//! produces exactly this structure; these helpers serve non-Android relays,
//! the simulator and tests.

use crate::codec::PACKET_LEN;
use crate::error::ProtocolError;

/// Bluetooth SIG company identifier reserved for testing.
pub const BLE_COMPANY_ID_TEST: u16 = 0xFFFF;

/// AD type "Manufacturer Specific Data".
pub const BLE_AD_TYPE_MANUFACTURER_DATA: u8 = 0xFF;

/// Length of the complete AD structure.
pub const BLE_AD_LEN: usize = 4 + PACKET_LEN;

/// Wraps a beacon into a Manufacturer Specific Data AD structure.
#[must_use]
pub fn ble_manufacturer_ad(beacon: &[u8; PACKET_LEN]) -> [u8; BLE_AD_LEN] {
    let mut ad = [0u8; BLE_AD_LEN];
    // The length byte counts everything after itself.
    ad[0] = (BLE_AD_LEN - 1) as u8;
    ad[1] = BLE_AD_TYPE_MANUFACTURER_DATA;
    ad[2..4].copy_from_slice(&BLE_COMPANY_ID_TEST.to_le_bytes());
    ad[4..].copy_from_slice(beacon);
    ad
}

/// Extracts the beacon from a GFC Manufacturer Specific Data AD structure.
///
/// # Errors
/// [`ProtocolError::NotGfcAdvertisement`] if length, AD type or company ID
/// do not match.
pub fn parse_ble_manufacturer_ad(ad: &[u8]) -> Result<[u8; PACKET_LEN], ProtocolError> {
    match ad {
        [len, ad_type, c0, c1, rest @ ..]
            if usize::from(*len) == BLE_AD_LEN - 1
                && *ad_type == BLE_AD_TYPE_MANUFACTURER_DATA
                && u16::from_le_bytes([*c0, *c1]) == BLE_COMPANY_ID_TEST =>
        {
            <[u8; PACKET_LEN]>::try_from(rest).map_err(|_| ProtocolError::NotGfcAdvertisement)
        }
        _ => Err(ProtocolError::NotGfcAdvertisement),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrap_and_parse() {
        let beacon = [0x42; PACKET_LEN];
        let ad = ble_manufacturer_ad(&beacon);
        assert_eq!(ad.len(), 17);
        assert!(ad.len() <= 31, "must fit legacy advertising payload");
        assert_eq!(&ad[..4], &[16, 0xFF, 0xFF, 0xFF]);
        assert_eq!(parse_ble_manufacturer_ad(&ad), Ok(beacon));
    }

    #[test]
    fn parse_rejects_foreign_data() {
        let ad = ble_manufacturer_ad(&[0; PACKET_LEN]);
        let mut other_company = ad;
        other_company[2] = 0x4C; // Apple, 0x004C
        other_company[3] = 0x00;
        assert!(parse_ble_manufacturer_ad(&other_company).is_err());
        assert!(parse_ble_manufacturer_ad(&ad[..16]).is_err());
        assert!(parse_ble_manufacturer_ad(&[]).is_err());
        let mut wrong_type = ad;
        wrong_type[1] = 0x16;
        assert!(parse_ble_manufacturer_ad(&wrong_type).is_err());
    }
}
