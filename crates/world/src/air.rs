//! The seam between a chip's WiFi MAC model and the world (docs/world.md, "What a SoC MAC
//! model must expose"). It is chip-neutral: the chip adapters translate between it and their
//! descriptors and registers.
//!
//! One received PPDU goes like this: the adapter asks `rx_due` with what its receive ring can
//! take, writes as many of the PPDU's MPDUs as fit, and reports the bitmap of those it wrote
//! with `rx_result`. The world decides from that what the access point sees (an ACK, a
//! block-ack, nothing) and what it does next.

/// Which PPDU a result is for.
pub type PpduId = u64;

/// The PHY a PPDU was sent with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub enum Phy {
    /// 802.11b DSSS/CCK: 1, 2, 5.5 or 11 Mbit/s (`rate_100kbps` 10, 20, 55, 110), long or
    /// short preamble.
    Dsss { rate_100kbps: u16, short_preamble: bool },
    /// 802.11a/g OFDM (ERP-OFDM in 2.4 GHz): 6, 9, 12, 18, 24, 36, 48, 54 Mbit/s.
    Ofdm { mbps: u8 },
    /// 802.11n HT-mixed, one spatial stream: MCS 0-7, 20 or 40 MHz, long or short guard interval.
    Ht { mcs: u8, sgi: bool, bw40: bool },
    /// 802.11ax HE SU, one spatial stream, 20 MHz: MCS 0-11, guard interval 800, 1600 or 3200 ns.
    He { mcs: u8, gi_ns: u16 },
}

/// What the receiver measured and decoded, for the chip's receive header (`rx_ctrl`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub struct RxMeta {
    pub rssi_dbm: i8,
    pub noise_dbm: i8,
    pub phy: Phy,
    /// (MPDUs in the A-MPDU, index of this MPDU); None for a single MPDU
    pub ampdu: Option<(u8, u8)>,
    pub channel: u8,
    /// 0 none, 1 above, 2 below
    pub secondary: u8,
    /// emulated µs at the end of the PPDU
    pub timestamp_us: u64,
}

/// A PPDU on the air for the station: one MPDU, or the MPDUs of an A-MPDU, delivered at the
/// PPDU's end.
#[derive(Clone, Debug, PartialEq, Eq, emu_snap::Snap)]
pub struct Ppdu {
    pub id: PpduId,
    /// the MPDUs without FCS
    pub mpdus: Vec<Vec<u8>>,
    pub meta: RxMeta,
}

/// What the station's receive ring can take now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub struct RxView {
    /// descriptors the hardware may fill, counted from where it would write next
    pub free_descriptors: u32,
    /// bytes those descriptors hold together
    pub free_bytes: u32,
    /// the adapter asks the air to hold its frames while the ring is full and to send one MPDU
    /// at a time: the S3, C3 and C6 pacing rule (docs/world.md, "The receive path today", step 10)
    pub paced: bool,
}

/// How the station's MAC sends a frame. Which rate the PLCP words ask for is not decoded yet
/// (docs/world.md, step 5); `phy` is None until it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, emu_snap::Snap)]
pub struct TxVector { pub phy: Option<Phy> }

/// What became of a frame the station sent: whether it was acknowledged, when the exchange
/// (backoff, the frame, SIFS, the acknowledgement) is over, and the signal-to-noise ratio (dB)
/// at which the station heard the acknowledgement.
#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub struct TxOutcome { pub acked: bool, pub done_at_us: u64, pub ack_snr_db: Option<u8> }

impl TxOutcome {
    /// The MAC's transmit result word as the WiFi libraries read it (`hal_mac_get_txq_pmd`,
    /// `hal_mac_get_txq_complete`, libpp of ESP-IDF v5.5 and v6.1): bits 15:12 the status
    /// `lmacProcessTxComplete` dispatches on (0 success, 5 ACK timeout); for an acknowledged frame
    /// bits 23:16 the ACK's SNR in dB and bit 24 marking it valid (the ESP32's library takes 127,
    /// "unknown", without it). `lmacProcessTxSuccess` passes the SNR to the rate control
    /// (`rcUpdateTxDone` -> `rcUpdateAckSnr`), whose `rcUpdateRate` lowers the rate when
    /// `rssi_margin` finds it under the rate's threshold (8 dB for 1 Mbit/s up to 33 for the
    /// fastest), so a station walked away steps down before its frames fail.
    pub fn result_word(&self) -> u32 {
        match (self.acked, self.ack_snr_db) {
            (true, Some(snr)) => 1 << 24 | (snr.min(126) as u32) << 16,
            (true, None) => 0,
            (false, _) => 5 << 12,
        }
    }
}

/// The air as a station's MAC sees it.
pub trait Air {
    /// The earliest emulated µs at which `rx_due` may have something, or None while nothing is
    /// pending. Before it, calling `rx_due` is a no-op, so a bus may skip the call.
    fn next_event_us(&self) -> Option<u64>;
    /// The PPDU due at `now_us`, if any, given what the ring can take. The adapter answers
    /// with `rx_result` before it asks again.
    fn rx_due(&mut self, now_us: u64, rx: &RxView) -> Option<Ppdu>;
    /// Which MPDUs of `ppdu` the hardware took (bit n for MPDU n).
    fn rx_result(&mut self, ppdu: PpduId, accepted: u64, now_us: u64);
    /// The station puts `frame` (without FCS) on the air at `now_us`.
    fn station_tx(&mut self, frame: &[u8], tx: TxVector, now_us: u64) -> TxOutcome;
    /// Where the station's radio is tuned, and whether its receiver is on.
    fn tuned(&mut self, channel: u8, rx_on: bool);
    /// Let the world run up to `now_us`: the network behind the access point answers and the
    /// host's sockets are read.
    fn advance_to(&mut self, now_us: u64);
}
