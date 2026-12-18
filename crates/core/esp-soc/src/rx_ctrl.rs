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

/// Which rate codes a MAC's transmit PLCP word carries.
#[derive(Clone, Copy, PartialEq, Eq, Debug, emu_snap::Snap)]
pub enum RateCodes {
    /// the ESP32, S3 and C3: HT MCS 0-7 at 0x10-0x17 (long GI) and 0x18-0x1F (short)
    Ht,
    /// the C6 and C5 (WiFi 6): MCS 0-9 at 0x10-0x19 and 0x1A-0x23, written modulo 32
    He,
}

/// The rate of a transmission from the PLCP1 word the WiFi library wrote for its slot
/// (`mac_tx_set_plcp1` in libpp, ESP-IDF v5.5, the same on the ESP32, S3, C6 and C5): bits 11:0
/// the length, bits 16:12 the `wifi_phy_rate_t` code (a rate above 0x1F modulo 32), bit 25 set
/// for HT and on the C6 and C5 bits 26:25 non-zero for HT, HE or VHT. A non-HT code that names
/// no rate (4) gives None. The world's access point is HT, so an HE code is taken as its HT MCS
/// (MCS 8 and 9 as 7).
pub fn tx_phy(plcp1: u32, codes: RateCodes) -> Option<Phy> {
    let code = ((plcp1 >> 12) & 0x1f) as u8;
    let ht = match codes { RateCodes::Ht => plcp1 & 1 << 25 != 0, RateCodes::He => plcp1 & 3 << 25 != 0 };
    if ht {
        let (mcs, sgi) = match codes {
            RateCodes::Ht => (code & 7, code >= 0x18),
            RateCodes::He => { let i = if code >= 0x10 { code - 0x10 } else { code + 0x10 }; if i < 10 { (i, false) } else { (i - 10, true) } }
        };
        return Some(Phy::Ht { mcs: mcs.min(7), sgi, bw40: false });
    }
    Some(match code {
        0..=3 => Phy::Dsss { rate_100kbps: [10, 20, 55, 110][code as usize], short_preamble: false },
        5..=7 => Phy::Dsss { rate_100kbps: [20, 55, 110][code as usize - 5], short_preamble: true },
        8..=15 => Phy::Ofdm { mbps: [48, 24, 12, 6, 54, 36, 18, 9][code as usize - 8] },
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transmit_plcp_words_give_the_rate_the_library_chose() {
        assert_eq!(tx_phy(0xb << 12 | 100, RateCodes::Ht), Some(Phy::Ofdm { mbps: 6 }));
        assert_eq!(tx_phy(0x0 << 12, RateCodes::Ht), Some(Phy::Dsss { rate_100kbps: 10, short_preamble: false }));
        assert_eq!(tx_phy(0x7 << 12, RateCodes::Ht), Some(Phy::Dsss { rate_100kbps: 110, short_preamble: true }));
        assert_eq!(tx_phy(1 << 25 | 0x17 << 12, RateCodes::Ht), Some(Phy::Ht { mcs: 7, sgi: false, bw40: false }));
        assert_eq!(tx_phy(1 << 25 | 0x1a << 12, RateCodes::Ht), Some(Phy::Ht { mcs: 2, sgi: true, bw40: false }));
        assert_eq!(tx_phy(1 << 25 | 0x1a << 12, RateCodes::He), Some(Phy::Ht { mcs: 0, sgi: true, bw40: false }));
        assert_eq!(tx_phy(1 << 25 | 0x01 << 12, RateCodes::He), Some(Phy::Ht { mcs: 7, sgi: true, bw40: false }), "0x21 is MCS 7 with short GI");
        assert_eq!(tx_phy(0x4 << 12, RateCodes::Ht), None);
    }

    #[test]
    fn rate_codes_are_those_of_wifi_phy_rate_t() {
        assert_eq!(legacy_rate_code(Phy::Dsss { rate_100kbps: 10, short_preamble: false }), 0x00);
        assert_eq!(legacy_rate_code(Phy::Dsss { rate_100kbps: 110, short_preamble: true }), 0x07);
        assert_eq!(legacy_rate_code(Phy::Ofdm { mbps: 6 }), 0x0b);
        assert_eq!(legacy_rate_code(Phy::Ofdm { mbps: 54 }), 0x0c);
        assert_eq!(phy_words(Phy::Ht { mcs: 7, sgi: true, bw40: false }, Some((4, 0))), (1 << 14, 7 | 1 << 27 | 1 << 31));
    }
}
