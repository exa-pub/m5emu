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
        Phy::Ht { .. } | Phy::He { .. } => 0,
    }
}

/// Words 0 (without RSSI and the bits above 15) and 1 of the header for `phy`, and the A-MPDU's
/// subframe count for word 2.
pub fn phy_words(phy: Phy, ampdu: Option<(u8, u8)>) -> (u32, u32) {
    let aggregation = u32::from(ampdu.is_some()) << 27;
    match phy {
        Phy::Ht { mcs, sgi, bw40 } => (1 << 14, mcs as u32 | u32::from(bw40) << 7 | aggregation | u32::from(sgi) << 31),
        // `wifi_pkt_rx_ctrl_t` has no HE: only the HE chips' own headers (`rx_bb_format`) carry it
        Phy::He { mcs, gi_ns } => (1 << 14, mcs.min(7) as u32 | aggregation | u32::from(gi_ns <= 800) << 31),
        other => (legacy_rate_code(other) << 8, aggregation),
    }
}

/// The PPDU format of the HE chips' receive header (`cur_bb_format`, `wifi_rx_bb_format_t` in
/// ESP-IDF's `esp_wifi_he_types.h`): 0 11b, 1 11g, 2 HT, 4 HE SU.
pub fn bb_format(phy: Phy) -> u32 {
    match phy { Phy::Dsss { .. } => 0, Phy::Ofdm { .. } => 1, Phy::Ht { .. } => 2, Phy::He { .. } => 4 }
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
/// for HT. On the C6 and C5 bits 26:25 are the format of an MCS code: 1 HT, 2 HE (the frame's
/// control word has bit 31 set, the peer is an HE access point), 3 VHT (the C5 in 5 GHz, taken as
/// HT here: its MCS 0-7 at 20 MHz are HT's, MCS 8 as 7); the codes 0x10-0x19 are MCS 0-9 with the
/// long guard interval (1.6 µs in HE), 0x1A-0x23 with the short one (0.8 µs in HE). A non-HT code
/// that names no rate (4) gives None.
pub fn tx_phy(plcp1: u32, codes: RateCodes) -> Option<Phy> {
    let code = ((plcp1 >> 12) & 0x1f) as u8;
    let format = match codes { RateCodes::Ht => (plcp1 >> 25) & 1, RateCodes::He => (plcp1 >> 25) & 3 };
    if format != 0 {
        let (mcs, sgi) = match codes {
            RateCodes::Ht => (code & 7, code >= 0x18),
            RateCodes::He => { let i = if code >= 0x10 { code - 0x10 } else { code + 0x10 }; if i < 10 { (i, false) } else { (i - 10, true) } }
        };
        if format == 2 { return Some(Phy::He { mcs, gi_ns: if sgi { 800 } else { 1600 } }); }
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
        // HE (bits 26:25 = 2): 0x17 is MCS 7 with the 1.6 µs GI, 0x21 (written 0x01) MCS 7 with 0.8
        assert_eq!(tx_phy(2 << 25 | 0x17 << 12, RateCodes::He), Some(Phy::He { mcs: 7, gi_ns: 1600 }));
        assert_eq!(tx_phy(2 << 25 | 0x01 << 12, RateCodes::He), Some(Phy::He { mcs: 7, gi_ns: 800 }));
        assert_eq!(tx_phy(2 << 25 | 0x03 << 12, RateCodes::He), Some(Phy::He { mcs: 9, gi_ns: 800 }));
        assert_eq!(tx_phy(3 << 25 | 0x13 << 12, RateCodes::He), Some(Phy::Ht { mcs: 3, sgi: false, bw40: false }), "VHT as HT");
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
