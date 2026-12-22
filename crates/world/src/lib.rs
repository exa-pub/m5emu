//! The world around the emulated device (docs/world/README.md): the air the WiFi MAC hears, the
//! network behind the access point, the boundary to the host's real network, and the clock,
//! seed and epoch everything in it is derived from.
//!
//! It knows no SoC, chip or board. A chip's MAC model sees only the [`Air`] trait: it asks
//! what is due on the air, says how much of its receive ring is free, reports what it took,
//! and hands over what the station sends. The rest of this crate is behind that seam.
//!
//! - [`capture`]: the air and the wire as a pcapng file (`--pcap`).
//! - [`clock`]: seed, random streams, epoch.
//! - [`air`]: the seam a SoC's MAC adapter talks to.
//! - [`wifi`]: 802.11 frames, the access point, the station's link to it.
//! - [`ambient`]: temperature, humidity, pressure, light, sound, the device's pose and battery.
//! - [`ble`]: BLE peers on the same medium, heard on the advertising channels.
//! - [`bt`]: the BR/EDR phone: inquiry, paging, the link as its master, LMP, L2CAP and profiles.
//! - [`net`]: the network behind the access point (DHCP, DNS, NTP), the NAT to the host, and
//!   the record/replay of what the host's network hands in.

pub mod air;
pub mod ambient;
pub mod ble;
pub mod bt;
pub mod capture;
pub mod clock;
pub mod net;
pub mod radio;
pub mod wifi;

pub use air::{Air, Phy, Ppdu, PpduId, RxMeta, RxView, TxOutcome, TxVector};
pub use clock::{Clock, SplitMix64};

/// A string as the inside of a JSON string literal.
pub(crate) fn json_escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""), '\\' => o.push_str("\\\\"), '\n' => o.push_str("\\n"), '\r' => o.push_str("\\r"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o
}
