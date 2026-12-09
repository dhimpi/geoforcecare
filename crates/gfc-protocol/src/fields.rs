//! Plaintext beacon fields and their 30-bit packing.
//!
//! ```text
//! plaintext30 (MSB → LSB)
//!   time   7 bit : epoch & 0b111 (3) ‖ minute-in-epoch 0..=14 (4)
//!   pos   16 bit : seg_no 0..=1023 (10) ‖ offset 0..=63 (6)
//!   status 7 bit : sos ‖ moving ‖ off_trail ‖ alert_ack (1 each) ‖ battery 0..=7 (3)
//! ```

use crate::error::ProtocolError;

/// Highest valid trail segment index (10 bits).
pub const MAX_SEG_NO: u16 = 1023;
/// Highest valid offset along a segment (6 bits); `offset = round(63 × fraction)`.
pub const MAX_OFFSET: u8 = 63;
/// Highest valid battery level (3 bits); `battery_pct ≈ level × 100 / 7`.
pub const MAX_BATTERY_LEVEL: u8 = 7;
/// Highest valid minute inside a 15-minute epoch.
pub const MAX_MINUTE: u8 = 14;

/// Decrypted content of a beacon.
///
/// Fields are private so that every value is range-checked once, in
/// [`BeaconFields::new`]; [`crate::encode`] can then never fail.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BeaconFields {
    seg_no: u16,
    offset: u8,
    sos: bool,
    moving: bool,
    off_trail: bool,
    alert_ack: bool,
    battery_level: u8,
    minute: u8,
}

impl BeaconFields {
    /// Validates ranges; all status flags start `false` (set them with
    /// the `with_*` builders).
    ///
    /// # Errors
    /// [`ProtocolError::FieldOutOfRange`] if `seg_no > 1023`, `offset > 63`,
    /// `battery_level > 7` or `minute > 14`.
    pub const fn new(
        seg_no: u16,
        offset: u8,
        battery_level: u8,
        minute: u8,
    ) -> Result<Self, ProtocolError> {
        if seg_no > MAX_SEG_NO {
            return Err(out_of_range("seg_no", seg_no as u32, MAX_SEG_NO as u32));
        }
        if offset > MAX_OFFSET {
            return Err(out_of_range("offset", offset as u32, MAX_OFFSET as u32));
        }
        if battery_level > MAX_BATTERY_LEVEL {
            return Err(out_of_range(
                "battery_level",
                battery_level as u32,
                MAX_BATTERY_LEVEL as u32,
            ));
        }
        if minute > MAX_MINUTE {
            return Err(out_of_range("minute", minute as u32, MAX_MINUTE as u32));
        }
        Ok(Self {
            seg_no,
            offset,
            sos: false,
            moving: false,
            off_trail: false,
            alert_ack: false,
            battery_level,
            minute,
        })
    }

    /// Sets the SOS flag.
    #[must_use]
    pub const fn with_sos(mut self, sos: bool) -> Self {
        self.sos = sos;
        self
    }

    /// Sets the "moving" flag (motion detected since the last beacon).
    #[must_use]
    pub const fn with_moving(mut self, moving: bool) -> Self {
        self.moving = moving;
        self
    }

    /// Sets the "off trail" flag; `seg_no`/`offset` then hold the nearest
    /// trail point.
    #[must_use]
    pub const fn with_off_trail(mut self, off_trail: bool) -> Self {
        self.off_trail = off_trail;
        self
    }

    /// Sets the "alert acknowledged" flag.
    #[must_use]
    pub const fn with_alert_ack(mut self, alert_ack: bool) -> Self {
        self.alert_ack = alert_ack;
        self
    }

    /// Segment index in the active trail graph of the trip's mountain.
    #[must_use]
    pub const fn seg_no(&self) -> u16 {
        self.seg_no
    }

    /// Position along the segment, `0..=63`.
    #[must_use]
    pub const fn offset(&self) -> u8 {
        self.offset
    }

    /// SOS flag.
    #[must_use]
    pub const fn sos(&self) -> bool {
        self.sos
    }

    /// Moving flag.
    #[must_use]
    pub const fn moving(&self) -> bool {
        self.moving
    }

    /// Off-trail flag.
    #[must_use]
    pub const fn off_trail(&self) -> bool {
        self.off_trail
    }

    /// Alert-acknowledged flag.
    #[must_use]
    pub const fn alert_ack(&self) -> bool {
        self.alert_ack
    }

    /// Battery level `0..=7`.
    #[must_use]
    pub const fn battery_level(&self) -> u8 {
        self.battery_level
    }

    /// Minute inside the epoch, `0..=14`.
    #[must_use]
    pub const fn minute(&self) -> u8 {
        self.minute
    }

    /// Approximate battery percentage, see [`battery_pct_from_level`].
    #[must_use]
    pub const fn battery_pct(&self) -> u8 {
        battery_pct_from_level(self.battery_level)
    }

    /// Packs the fields plus `epoch & 0b111` into the 30-bit plaintext.
    pub(crate) const fn to_plaintext30(self, epoch: u64) -> u32 {
        let epoch_lo3 = (epoch & 0b111) as u32;
        (epoch_lo3 << 27)
            | ((self.minute as u32 & 0xF) << 23)
            | ((self.seg_no as u32 & 0x3FF) << 13)
            | ((self.offset as u32 & 0x3F) << 7)
            | ((self.sos as u32) << 6)
            | ((self.moving as u32) << 5)
            | ((self.off_trail as u32) << 4)
            | ((self.alert_ack as u32) << 3)
            | (self.battery_level as u32 & 0b111)
    }

    /// Unpacks a 30-bit plaintext into `(epoch & 0b111, fields)` without
    /// range checks; [`crate::decode_verify`] checks the epoch bits first,
    /// then [`Self::check_ranges`].
    pub(crate) const fn from_plaintext30(pt: u32) -> (u8, Self) {
        let epoch_lo3 = ((pt >> 27) & 0b111) as u8;
        let fields = Self {
            minute: ((pt >> 23) & 0xF) as u8,
            seg_no: ((pt >> 13) & 0x3FF) as u16,
            offset: ((pt >> 7) & 0x3F) as u8,
            sos: (pt >> 6) & 1 == 1,
            moving: (pt >> 5) & 1 == 1,
            off_trail: (pt >> 4) & 1 == 1,
            alert_ack: (pt >> 3) & 1 == 1,
            battery_level: (pt & 0b111) as u8,
        };
        (epoch_lo3, fields)
    }

    /// Re-validates ranges of a decoded value, keeping all flags. Only
    /// `minute` can actually be out of range (4 bits hold 0..=15); the other
    /// fields are limited by their bit width.
    pub(crate) const fn check_ranges(self) -> Result<Self, ProtocolError> {
        match Self::new(self.seg_no, self.offset, self.battery_level, self.minute) {
            Ok(_) => Ok(self),
            Err(e) => Err(e),
        }
    }
}

const fn out_of_range(field: &'static str, value: u32, max: u32) -> ProtocolError {
    ProtocolError::FieldOutOfRange { field, value, max }
}

/// `battery_pct ≈ level × 100 / 7`, rounded to nearest. Levels above 7 are
/// treated as 7.
#[must_use]
pub const fn battery_pct_from_level(level: u8) -> u8 {
    let clamped = if level > MAX_BATTERY_LEVEL {
        MAX_BATTERY_LEVEL
    } else {
        level
    };
    let level = clamped as u16;
    // round(level × 100 / 7) = floor((level × 200 + 7) / 14); max 100.
    ((level * 200 + 7) / 14) as u8
}

/// Inverse of [`battery_pct_from_level`]: `round(pct × 7 / 100)`.
/// Percentages above 100 are treated as 100.
#[must_use]
pub const fn battery_level_from_pct(pct: u8) -> u8 {
    let clamped = if pct > 100 { 100 } else { pct };
    let pct = clamped as u16;
    // round(pct × 7 / 100) = floor((pct × 14 + 100) / 200); max 7.
    ((pct * 14 + 100) / 200) as u8
}

/// `offset = round(63 × fraction)` for a position `fraction` (0.0..=1.0)
/// along a segment. Values outside the range are clamped; NaN maps to 0.
#[must_use]
pub fn offset_from_fraction(fraction: f64) -> u8 {
    if fraction.is_nan() || fraction <= 0.0 {
        0
    } else if fraction >= 1.0 {
        MAX_OFFSET
    } else {
        // 0 < fraction < 1 ⇒ 0.5 < x < 63.5: truncation after +0.5 rounds
        // half up and stays within 0..=63.
        (fraction * f64::from(MAX_OFFSET) + 0.5) as u8
    }
}

/// Fraction along the segment represented by `offset` (`offset / 63`).
/// Offsets above 63 are treated as 63.
#[must_use]
pub fn fraction_from_offset(offset: u8) -> f64 {
    let offset = if offset > MAX_OFFSET {
        MAX_OFFSET
    } else {
        offset
    };
    f64::from(offset) / f64::from(MAX_OFFSET)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_rejects_out_of_range() {
        assert!(BeaconFields::new(1023, 63, 7, 14).is_ok());
        assert_eq!(
            BeaconFields::new(1024, 0, 0, 0),
            Err(ProtocolError::FieldOutOfRange {
                field: "seg_no",
                value: 1024,
                max: 1023
            })
        );
        assert!(BeaconFields::new(0, 64, 0, 0).is_err());
        assert!(BeaconFields::new(0, 0, 8, 0).is_err());
        assert!(BeaconFields::new(0, 0, 0, 15).is_err());
    }

    #[test]
    fn plaintext_layout_is_msb_first() {
        // Only one field set at a time → exactly the documented bit position.
        let zero = BeaconFields::new(0, 0, 0, 0).unwrap();
        assert_eq!(zero.to_plaintext30(0), 0);
        assert_eq!(zero.to_plaintext30(0b101), 0b101 << 27);
        assert_eq!(
            BeaconFields::new(0, 0, 0, 14).unwrap().to_plaintext30(0),
            14 << 23
        );
        assert_eq!(
            BeaconFields::new(1023, 0, 0, 0).unwrap().to_plaintext30(0),
            1023 << 13
        );
        assert_eq!(
            BeaconFields::new(0, 63, 0, 0).unwrap().to_plaintext30(0),
            63 << 7
        );
        assert_eq!(zero.with_sos(true).to_plaintext30(0), 1 << 6);
        assert_eq!(zero.with_moving(true).to_plaintext30(0), 1 << 5);
        assert_eq!(zero.with_off_trail(true).to_plaintext30(0), 1 << 4);
        assert_eq!(zero.with_alert_ack(true).to_plaintext30(0), 1 << 3);
        assert_eq!(
            BeaconFields::new(0, 0, 7, 0).unwrap().to_plaintext30(0),
            0b111
        );
        // Everything set fills exactly 30 bits (epoch bits 0b111, minute 14).
        let all = BeaconFields::new(1023, 63, 7, 14)
            .unwrap()
            .with_sos(true)
            .with_moving(true)
            .with_off_trail(true)
            .with_alert_ack(true);
        assert_eq!(all.to_plaintext30(7), (1 << 30) - 1 - (1 << 23));
    }

    #[test]
    fn plaintext_roundtrip_keeps_every_flag() {
        for flags in 0u8..16 {
            let f = BeaconFields::new(517, 42, 5, 9)
                .unwrap()
                .with_sos(flags & 1 != 0)
                .with_moving(flags & 2 != 0)
                .with_off_trail(flags & 4 != 0)
                .with_alert_ack(flags & 8 != 0);
            let (lo3, g) = BeaconFields::from_plaintext30(f.to_plaintext30(0xDEAD_BEEF));
            assert_eq!(lo3, 0b111);
            assert_eq!(g, f);
            assert_eq!(g.check_ranges(), Ok(f), "check_ranges must not drop flags");
        }
    }

    #[test]
    fn battery_conversions() {
        assert_eq!(battery_pct_from_level(0), 0);
        assert_eq!(battery_pct_from_level(1), 14);
        assert_eq!(battery_pct_from_level(3), 43);
        assert_eq!(battery_pct_from_level(7), 100);
        assert_eq!(battery_pct_from_level(200), 100);
        assert_eq!(battery_level_from_pct(0), 0);
        assert_eq!(battery_level_from_pct(7), 0);
        assert_eq!(battery_level_from_pct(8), 1);
        assert_eq!(battery_level_from_pct(50), 4);
        assert_eq!(battery_level_from_pct(100), 7);
        assert_eq!(battery_level_from_pct(255), 7);
        for level in 0..=7 {
            assert_eq!(battery_level_from_pct(battery_pct_from_level(level)), level);
        }
    }

    #[test]
    fn offset_conversions() {
        assert_eq!(offset_from_fraction(f64::NAN), 0);
        assert_eq!(offset_from_fraction(-1.0), 0);
        assert_eq!(offset_from_fraction(0.0), 0);
        assert_eq!(offset_from_fraction(0.5), 32); // 31.5 rounds half up
        assert_eq!(offset_from_fraction(0.999), 63);
        assert_eq!(offset_from_fraction(1.0), 63);
        assert_eq!(offset_from_fraction(7.0), 63);
        for offset in 0..=63 {
            assert_eq!(offset_from_fraction(fraction_from_offset(offset)), offset);
        }
        assert!((fraction_from_offset(255) - 1.0).abs() < f64::EPSILON);
    }
}
