//! The receive header Espressif's WiFi MACs write in front of a frame, `wifi_pkt_rx_ctrl_t` in
//! ESP-IDF (`components/esp_wifi/include/local/esp_wifi_types_native.h`): the fields that are the
//! same on the ESP32, S3 and C3. Where the noise floor sits and how RSSI is coded differ per chip;
//! the chip's adapter places those.
//!
//! Word 0: `rssi:8`, `rate:5` (the `wifi_phy_rate_t` code of a non-HT frame), 1 reserved bit,
//! `sig_mode:2` (0 non-HT, 1 HT). Word 1: `mcs:7`, `cwb:1`, 16 reserved bits, `smoothing:1`,
//! `not_sounding:1`, 1 reserved bit, `aggregation:1`, `stbc:2`, `fec_coding:1`, `sgi:1`. The
//! ampdu count, channel and secondary channel follow the noise floor's byte in word 2.

use world::Phy;

/// The `wifi_phy_rate_t` code of a non-HT rate (ESP-IDF `esp_wifi_types_generic.h`): the DSSS rates
/// 0-3 (long preamble) and 5-7 (short), the OFDM rates by their SIGNAL field's RATE bits.
pub fn legacy_rate_code(phy: Phy) -> u32 {
    match phy {
        Phy::Dsss { rate_100kbps, short_preamble } => {
            let long = match rate_100kbps { 20 => 1, 55 => 2, 110 => 3, _ => 0 };
            if short_preamble && long != 0 { long + 4 } else { long }
        }
        Phy::Ofdm { mbps } => match mbps { 48 => 0x8, 24 => 0x9, 12 => 0xa, 6 => 0xb, 54 => 0xc, 36 => 0xd, 18 => 0xe, _ => 0xf },
        Phy::Ht { .. } => 0,
    }
}

/// Words 0 (without RSSI and the bits above 15) and 1 of the header for `phy`, and the A-MPDU's
/// subframe count for word 2.
pub fn phy_words(phy: Phy, ampdu: Option<(u8, u8)>) -> (u32, u32) {
    let aggregation = u32::from(ampdu.is_some()) << 27;
    match phy {
        Phy::Ht { mcs, sgi, bw40 } => (1 << 14, mcs as u32 | u32::from(bw40) << 7 | aggregation | u32::from(sgi) << 31),
        other => (legacy_rate_code(other) << 8, aggregation),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_codes_are_those_of_wifi_phy_rate_t() {
        assert_eq!(legacy_rate_code(Phy::Dsss { rate_100kbps: 10, short_preamble: false }), 0x00);
        assert_eq!(legacy_rate_code(Phy::Dsss { rate_100kbps: 110, short_preamble: true }), 0x07);
        assert_eq!(legacy_rate_code(Phy::Ofdm { mbps: 6 }), 0x0b);
        assert_eq!(legacy_rate_code(Phy::Ofdm { mbps: 54 }), 0x0c);
        assert_eq!(phy_words(Phy::Ht { mcs: 7, sgi: true, bw40: false }, Some((4, 0))), (1 << 14, 7 | 1 << 27 | 1 << 31));
    }
}
