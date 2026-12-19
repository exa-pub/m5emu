//! Airtime and the timing of the 2.4 GHz medium, from IEEE 802.11-2020:
//!
//! - DSSS/CCK (clauses 15, 16): TXTIME = preamble + PLCP header (192 µs long, 96 µs short) +
//!   ceil(8 × LENGTH / rate).
//! - ERP-OFDM (clauses 17, 18): TXTIME = 16 (preamble) + 4 (SIGNAL) + 4 × N_SYM + 6 (signal
//!   extension, 2.4 GHz), N_SYM = ceil((16 + 8 × LENGTH + 6) / N_DBPS).
//! - HT-mixed, one spatial stream (clause 19.4.3): TXTIME = 16 + 4 (L-SIG) + 8 (HT-SIG) + 4
//!   (HT-STF) + 4 (one HT-LTF) + the data symbols (4 µs, or 3.6 µs with the short guard interval,
//!   rounded up to a 4 µs boundary) + 6 (signal extension).
//! - HE SU, one spatial stream, 20 MHz (IEEE 802.11ax-2021 27.4.3): TXTIME = 16 (L-STF, L-LTF) +
//!   4 (L-SIG) + 4 (RL-SIG) + 8 (HE-SIG-A) + 4 (HE-STF) + one HE-LTF (2x, 6.4 µs + GI; 4x,
//!   12.8 µs + GI with the 3.2 µs GI) + N_SYM × (12.8 µs + GI) + the packet extension (taken as 0,
//!   **guess**: it follows the receiver's nominal packet padding) + 6 (signal extension),
//!   N_SYM = ceil((16 + 8 × LENGTH + 6) / N_DBPS) with N_DBPS of the 242-tone RU (234 data
//!   subcarriers; table 27-64: MCS 0 117 to MCS 11 1950).
//! - SIFS 10 µs, short slot 9 µs (ERP, clause 18.4.4); AIFS = SIFS + AIFSN × slot (10.22.2.4).
//! - Control responses (ACK, BlockAck) go at the highest basic rate not above the rate of the
//!   frame they answer, of the same modulation class, else at the highest mandatory one
//!   (10.6.6.5.2); an HT PPDU answers by its non-HT reference rate (10.6.6.5.3).
//!
//! LENGTH is the MPDU with its FCS, or for an A-MPDU the sum of subframes with their delimiters
//! and padding (`ampdu_length`).

use crate::air::Phy;

pub const SIFS_US: u64 = 10;
pub const SLOT_US: u64 = 9;
/// ACK: frame control, duration, RA, FCS.
pub const ACK_BYTES: usize = 14;
/// Compressed BlockAck: 16 bytes of header, BA control, starting sequence, 8-byte bitmap, FCS.
pub const BLOCK_ACK_BYTES: usize = 32;

/// Data bits per OFDM symbol of a legacy rate.
fn ofdm_ndbps(mbps: u8) -> u64 {
    match mbps { 6 => 24, 9 => 36, 12 => 48, 18 => 72, 24 => 96, 36 => 144, 48 => 192, _ => 216 }
}
/// Data bits per symbol of HT MCS 0-7, one stream (IEEE 802.11-2020 tables 19-27, 19-28).
pub(crate) fn ht_ndbps(mcs: u8, bw40: bool) -> u64 {
    const HT20: [u64; 8] = [26, 52, 78, 104, 156, 208, 234, 260];
    const HT40: [u64; 8] = [54, 108, 162, 216, 324, 432, 486, 540];
    (if bw40 { HT40 } else { HT20 })[(mcs & 7) as usize]
}

/// Data bits per symbol of HE MCS 0-11, one stream, a 242-tone RU (IEEE 802.11ax-2021 table
/// 27-64): 234 data subcarriers × bits per subcarrier × the coding rate.
pub(crate) fn he_ndbps(mcs: u8) -> u64 {
    const HE20: [u64; 12] = [117, 234, 351, 468, 702, 936, 1053, 1170, 1404, 1560, 1755, 1950];
    HE20[(mcs as usize).min(11)]
}

/// How long `bytes` (FCS included) take on the air at `phy`, in µs.
pub fn airtime_us(phy: Phy, bytes: usize) -> u64 {
    let bits = 8 * bytes as u64;
    match phy {
        Phy::Dsss { rate_100kbps, short_preamble } => {
            let plcp = if short_preamble && rate_100kbps > 10 { 96 } else { 192 };
            plcp + (bits * 10).div_ceil(rate_100kbps.max(10) as u64)
        }
        Phy::Ofdm { mbps } => 16 + 4 + 4 * (16 + bits + 6).div_ceil(ofdm_ndbps(mbps)) + 6,
        Phy::Ht { mcs, sgi, bw40 } => {
            let nsym = (16 + bits + 6).div_ceil(ht_ndbps(mcs, bw40));
            // 3.6 µs symbols end on a 4 µs boundary: 4 × ceil(3.6 × N_SYM / 4)
            let data = if sgi { 4 * (36 * nsym).div_ceil(40) } else { 4 * nsym };
            16 + 4 + 8 + 4 + 4 + data + 6
        }
        Phy::He { mcs, gi_ns } => {
            let gi = gi_ns as u64;
            let ltf = if gi_ns >= 3200 { 12_800 } else { 6_400 } + gi;
            let nsym = (16 + bits + 6).div_ceil(he_ndbps(mcs));
            let ns = (16 + 4 + 4 + 8 + 4) * 1000 + ltf + nsym * (12_800 + gi) + 6_000;
            ns.div_ceil(1000)
        }
    }
}

/// The rate in units of 100 kbit/s (for logs and the rate fields of `rx_ctrl`).
pub fn rate_100kbps(phy: Phy) -> u32 {
    match phy {
        Phy::Dsss { rate_100kbps, .. } => rate_100kbps as u32,
        Phy::Ofdm { mbps } => mbps as u32 * 10,
        Phy::Ht { mcs, sgi, bw40 } => {
            let base = ht_ndbps(mcs, bw40) as u32 * 10 / 4;   // bits per 4 µs symbol -> 100 kbit/s
            if sgi { base * 10 / 9 } else { base }
        }
        Phy::He { mcs, gi_ns } => (he_ndbps(mcs) * 10_000 / (12_800 + gi_ns as u64)) as u32,
    }
}

/// The PHY of the ACK or BlockAck that answers a frame sent at `phy`, in a BSS whose basic rate
/// set is the four DSSS/CCK rates (as this access point advertises): DSSS is answered at the
/// highest basic DSSS rate not above it, OFDM and HT at the highest mandatory OFDM rate (6, 12,
/// 24 Mbit/s) not above the frame's (non-HT reference) rate.
pub fn response_phy(phy: Phy) -> Phy {
    let ofdm = |mbps: u8| Phy::Ofdm { mbps: [24u8, 12, 6].into_iter().find(|&m| m <= mbps).unwrap_or(6) };
    match phy {
        Phy::Dsss { rate_100kbps, .. } => Phy::Dsss { rate_100kbps: [110u16, 55, 20, 10].into_iter().find(|&r| r <= rate_100kbps).unwrap_or(10), short_preamble: false },
        Phy::Ofdm { mbps } => ofdm(mbps),
        // the non-HT reference rate of MCS 0-7 (10.6.6.5.3, table 10-10)
        Phy::Ht { mcs, .. } => ofdm([6u8, 12, 18, 24, 36, 48, 54, 54][(mcs & 7) as usize]),
        // HE MCS 0-7 have the modulations and codings of HT MCS 0-7; 8-11 are above 54
        Phy::He { mcs, .. } => ofdm([6u8, 12, 18, 24, 36, 48, 54, 54, 54, 54, 54, 54][(mcs as usize).min(11)]),
    }
}

/// The ACK to a frame sent at `phy`: SIFS, then the ACK.
pub fn ack_us(phy: Phy) -> u64 { SIFS_US + airtime_us(response_phy(phy), ACK_BYTES) }
/// The BlockAck to an A-MPDU sent at `phy`: SIFS, then the BlockAck.
pub fn block_ack_us(phy: Phy) -> u64 { SIFS_US + airtime_us(response_phy(phy), BLOCK_ACK_BYTES) }
/// AIFS for an AIFSN.
pub fn aifs_us(aifsn: u64) -> u64 { SIFS_US + aifsn * SLOT_US }

/// The length of an A-MPDU of MPDUs of these lengths (FCS included): each subframe is a 4-byte
/// delimiter and the MPDU, padded to 4 bytes except the last (IEEE 802.11-2020 9.7.1).
pub fn ampdu_length(mpdu_bytes: impl IntoIterator<Item = usize>) -> usize {
    let v: Vec<usize> = mpdu_bytes.into_iter().collect();
    v.iter().enumerate().map(|(i, &l)| 4 + if i + 1 < v.len() { l.next_multiple_of(4) } else { l }).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn airtime_matches_the_standards_formulas() {
        // a 98-byte beacon (+4 FCS) at 1 Mbit/s with the long preamble: 192 + 816 µs
        assert_eq!(airtime_us(Phy::Dsss { rate_100kbps: 10, short_preamble: false }, 102), 1008);
        // 1500 + 4 bytes at 54 Mbit/s: N_SYM = ceil((16 + 12032 + 6) / 216) = 56 -> 20 + 224 + 6
        assert_eq!(airtime_us(Phy::Ofdm { mbps: 54 }, 1504), 250);
        // an ACK at 24 Mbit/s: ceil(134 / 96) = 2 symbols -> 20 + 8 + 6
        assert_eq!(airtime_us(Phy::Ofdm { mbps: 24 }, ACK_BYTES), 34);
        // HT MCS 7, long GI: ceil(12054 / 260) = 47 symbols -> 36 + 188 + 6
        assert_eq!(airtime_us(Phy::Ht { mcs: 7, sgi: false, bw40: false }, 1504), 230);
        // short GI: 47 × 3.6 = 169.2 -> 172
        assert_eq!(airtime_us(Phy::Ht { mcs: 7, sgi: true, bw40: false }, 1504), 214);
    }

    #[test]
    fn he_su_airtime_and_rates_follow_802_11ax() {
        // MCS 7, 0.8 µs GI: 1170 bits per 13.6 µs symbol, 86.0 Mbit/s (ESP-IDF's table: 86)
        assert_eq!(rate_100kbps(Phy::He { mcs: 7, gi_ns: 800 }), 860);
        assert_eq!(rate_100kbps(Phy::He { mcs: 9, gi_ns: 800 }), 1147);
        assert_eq!(rate_100kbps(Phy::He { mcs: 0, gi_ns: 1600 }), 81);
        // 1504 bytes at MCS 7: ceil(12054 / 1170) = 11 symbols -> 36 + 7.2 + 149.6 + 6 = 198.8
        assert_eq!(airtime_us(Phy::He { mcs: 7, gi_ns: 800 }, 1504), 199);
        assert_eq!(response_phy(Phy::He { mcs: 9, gi_ns: 800 }), Phy::Ofdm { mbps: 24 });
    }

    #[test]
    fn responses_go_at_the_basic_or_mandatory_rate_below_the_frame() {
        assert_eq!(response_phy(Phy::Ofdm { mbps: 54 }), Phy::Ofdm { mbps: 24 });
        assert_eq!(response_phy(Phy::Ofdm { mbps: 9 }), Phy::Ofdm { mbps: 6 });
        assert_eq!(response_phy(Phy::Ht { mcs: 1, sgi: false, bw40: false }), Phy::Ofdm { mbps: 12 });
        assert_eq!(response_phy(Phy::Dsss { rate_100kbps: 55, short_preamble: true }), Phy::Dsss { rate_100kbps: 55, short_preamble: false });
        assert_eq!(rate_100kbps(Phy::Ht { mcs: 7, sgi: false, bw40: false }), 650);
        assert_eq!(rate_100kbps(Phy::Ht { mcs: 7, sgi: true, bw40: false }), 722);
    }

    #[test]
    fn ampdu_subframes_carry_a_delimiter_and_pad_all_but_the_last() {
        assert_eq!(ampdu_length([1538, 1538]), 4 + 1540 + 4 + 1538);
        assert_eq!(ampdu_length([100]), 104);
    }
}
