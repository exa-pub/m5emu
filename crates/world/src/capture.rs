//! What is on the air and on the wire, as a pcapng file (`m5emu --pcap FILE`), for a dissector
//! that is not ours: Wireshark reads it, and `scripts/pcap-check.py` runs tshark over the proofs.
//!
//! One interface per medium, with the link types of [tcpdump's list][linktypes]:
//!
//! - WiFi: 802.11 with [radiotap][radiotap] (the rate, channel, RSSI and A-MPDU of each frame) and an
//!   FCS. The MAC models hand frames over as firmware sees them, in the clear with room for the
//!   CCMP header and MIC; here they are encrypted under the key both ends installed, as they
//!   would be on the air, so that a reader with the passphrase checks the handshake and the
//!   keys. The access point's RTS and the control responses, which exist in the model only as
//!   outcomes and airtime, are written as the frames they stand for.
//! - Ethernet: what goes in and out of an emulated network ([`crate::net::VirtualNet`]).
//! - BLE: link layer PDUs with the access address and the CRC (`LE_LL_WITH_PHDR`).
//! - HCI: the H4 packets between firmware's host and a packet-level controller (`--ble`).
//!
//! The file is the process's: a run opens it before the machine starts and nothing in the
//! emulation reads it, so it changes no result. Times are emulated µs. Frames are written in the
//! order of their times: a frame the station queues is known before the access point's frame that
//! ends first.
//!
//! [linktypes]: https://www.tcpdump.org/linktypes.html
//! [radiotap]: https://www.radiotap.org/fields/defined

use crate::air::Phy;
use std::collections::BTreeMap;
use std::io::{self, Write};
use std::sync::{Mutex, OnceLock};

/// The interfaces, in the order of their description blocks: name and link type.
const INTERFACES: [(&str, u16); 4] = [("wifi", 127), ("ethernet", 1), ("ble", 256), ("hci", 201)];
const WIFI: u32 = 0;
const ETHERNET: u32 = 1;
const BLE: u32 = 2;
const HCI: u32 = 3;
/// How long a frame waits for earlier ones that are reported later: longer than any PPDU with
/// its retries and responses.
const REORDER_US: u64 = 1_000_000;

struct Writer { out: Box<dyn Write + Send>, pending: BTreeMap<(u64, u64), Vec<u8>>, count: u64, latest_us: u64, flushed_us: u64, failed: bool }

static CAPTURE: OnceLock<Mutex<Writer>> = OnceLock::new();

/// Which way a frame goes, seen from the emulated device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction { ToDevice, FromDevice }

fn block(kind: u32, body: &[u8]) -> Vec<u8> {
    let len = (12 + body.len().next_multiple_of(4)) as u32;
    let mut b = Vec::with_capacity(len as usize);
    b.extend_from_slice(&kind.to_le_bytes());
    b.extend_from_slice(&len.to_le_bytes());
    b.extend_from_slice(body);
    b.resize(len as usize - 4, 0);
    b.extend_from_slice(&len.to_le_bytes());
    b
}
fn option(code: u16, value: &[u8]) -> Vec<u8> {
    let mut o = code.to_le_bytes().to_vec();
    o.extend_from_slice(&(value.len() as u16).to_le_bytes());
    o.extend_from_slice(value);
    o.resize(o.len().next_multiple_of(4), 0);
    o
}
/// The section header and one interface description per medium (µs timestamps, the default).
fn header() -> Vec<u8> {
    let mut shb = 0x1a2b_3c4du32.to_le_bytes().to_vec();
    shb.extend_from_slice(&[1, 0, 0, 0]);
    shb.extend_from_slice(&[0xff; 8]);
    let mut h = block(0x0a0d_0d0a, &shb);
    for (name, link) in INTERFACES {
        let mut idb = link.to_le_bytes().to_vec();
        idb.extend_from_slice(&[0; 6]);
        idb.extend(option(2, name.as_bytes()));
        idb.extend_from_slice(&[0; 4]);
        h.extend(block(1, &idb));
    }
    h
}
fn packet(interface: u32, at_us: u64, dir: Direction, data: &[u8]) -> Vec<u8> {
    let mut b = interface.to_le_bytes().to_vec();
    b.extend_from_slice(&((at_us >> 32) as u32).to_le_bytes());
    b.extend_from_slice(&(at_us as u32).to_le_bytes());
    b.extend_from_slice(&(data.len() as u32).to_le_bytes());
    b.extend_from_slice(&(data.len() as u32).to_le_bytes());
    b.extend_from_slice(data);
    b.resize(b.len().next_multiple_of(4), 0);
    b.extend(option(2, &(if dir == Direction::ToDevice { 1u32 } else { 2 }).to_le_bytes()));
    b.extend_from_slice(&[0; 4]);
    block(6, &b)
}

impl Writer {
    fn new(mut out: Box<dyn Write + Send>) -> io::Result<Self> {
        out.write_all(&header())?;
        Ok(Writer { out, pending: BTreeMap::new(), count: 0, latest_us: 0, flushed_us: 0, failed: false })
    }
    fn push(&mut self, interface: u32, at_us: u64, dir: Direction, data: &[u8]) {
        self.count += 1;
        self.pending.insert((at_us, self.count), packet(interface, at_us, dir, data));
        self.latest_us = self.latest_us.max(at_us);
        self.write_until(self.latest_us.saturating_sub(REORDER_US));
        // a run that is stopped from outside leaves a file that ends a second or two early
        if self.latest_us - self.flushed_us >= REORDER_US { self.flushed_us = self.latest_us; self.failed |= self.out.flush().is_err(); }
    }
    fn write_until(&mut self, until_us: u64) {
        while self.pending.first_key_value().is_some_and(|((t, _), _)| *t <= until_us) {
            let (_, b) = self.pending.pop_first().unwrap();
            if !self.failed && self.out.write_all(&b).is_err() { self.failed = true; }
        }
    }
}

/// Write everything from now on to `path`. One capture per process.
pub fn open(path: &str) -> io::Result<()> {
    let w = Writer::new(Box::new(io::BufWriter::new(std::fs::File::create(path)?)))?;
    CAPTURE.set(Mutex::new(w)).map_err(|_| io::Error::other("a capture is open already"))
}
/// Whether a capture is open.
#[inline]
pub fn on() -> bool { CAPTURE.get().is_some() }
/// Write what still waits: at the end of the run. Fails if anything could not be written.
pub fn finish() -> io::Result<()> {
    let Some(Ok(mut w)) = CAPTURE.get().map(Mutex::lock) else { return Ok(()) };
    w.write_until(u64::MAX);
    if w.failed { return Err(io::Error::other("the capture could not be written")); }
    w.out.flush()
}
fn push(interface: u32, at_us: u64, dir: Direction, data: &[u8]) {
    if let Some(Ok(mut w)) = CAPTURE.get().map(Mutex::lock) { w.push(interface, at_us, dir, data); }
}

/// What the medium knows of an 802.11 frame besides its bytes.
#[derive(Clone, Copy, Debug)]
pub struct WifiFrame { pub at_us: u64, pub dir: Direction, pub phy: Phy, pub channel: u8, pub rssi_dbm: i8, pub noise_dbm: i8,
                       /// the A-MPDU it is in (a number of its own) and whether it is its last subframe
                       pub ampdu: Option<(u32, bool)> }

/// The radiotap header: TSFT, flags (an FCS follows), rate, channel, signal, noise, then MCS,
/// A-MPDU status and HE where they apply, each at its natural alignment.
fn radiotap(f: &WifiFrame) -> Vec<u8> {
    let mut present = 1u32 | 1 << 1 | 1 << 3 | 1 << 5 | 1 << 6;
    let mut b = vec![0u8; 8];
    let align = |b: &mut Vec<u8>, n: usize| b.resize(b.len().next_multiple_of(n), 0);
    b.extend_from_slice(&f.at_us.to_le_bytes());
    let (short_preamble, sgi) = match f.phy { Phy::Dsss { short_preamble, .. } => (short_preamble, false), Phy::Ht { sgi, .. } => (false, sgi), _ => (false, false) };
    b.push(0x10 | if short_preamble { 0x02 } else { 0 } | if sgi { 0x80 } else { 0 });
    match f.phy {
        Phy::Dsss { rate_100kbps, .. } => { present |= 1 << 2; b.push((rate_100kbps / 5) as u8); }
        Phy::Ofdm { mbps } => { present |= 1 << 2; b.push(mbps * 2); }
        _ => {}
    }
    align(&mut b, 2);
    let band = if f.channel > 14 { 0x0100u16 } else { 0x0080 };
    let kind = if matches!(f.phy, Phy::Dsss { .. }) { 0x0020u16 } else { 0x0040 };                       // CCK or OFDM
    b.extend_from_slice(&(crate::radio::channel_mhz(f.channel) as u16).to_le_bytes());
    b.extend_from_slice(&(band | kind).to_le_bytes());
    b.push(f.rssi_dbm as u8);
    b.push(f.noise_dbm as u8);
    if let Phy::Ht { mcs, sgi, bw40 } = f.phy {
        present |= 1 << 19;
        // everything known: bandwidth, MCS, guard interval; HT-mixed format, BCC, no STBC, no extension streams
        b.extend_from_slice(&[0x7f, bw40 as u8 | (sgi as u8) << 2, mcs]);
    }
    if let Some((reference, last)) = f.ampdu {
        present |= 1 << 20;
        align(&mut b, 4);
        b.extend_from_slice(&reference.to_le_bytes());
        b.extend_from_slice(&(0x0004u16 | if last { 0x0008 } else { 0 }).to_le_bytes());
        b.extend_from_slice(&[0, 0]);
    }
    if let Phy::He { mcs, gi_ns } = f.phy {
        present |= 1 << 23;
        align(&mut b, 2);
        let gi = match gi_ns { 800 => 0u16, 1600 => 1, _ => 2 };
        // HE SU; data MCS and bandwidth known; GI known; 20 MHz; one space-time stream
        for v in [0x0020u16 | 0x4000, 0x0002, (mcs as u16) << 8, 0, gi << 4, 1] { b.extend_from_slice(&v.to_le_bytes()); }
    }
    let len = b.len() as u16;
    b[2..4].copy_from_slice(&len.to_le_bytes());
    b[4..8].copy_from_slice(&present.to_le_bytes());
    b
}

/// An MPDU without its FCS, as the MAC models carry it. A protected one is encrypted with `key`.
pub(crate) fn wifi(info: WifiFrame, mpdu: &[u8], key: Option<&[u8; 16]>) {
    let mut b = radiotap(&info);
    let at = b.len();
    match key { Some(k) if mpdu.len() >= 2 && mpdu[1] & 0x40 != 0 => b.extend(ccmp_encrypt(mpdu, k)), _ => b.extend_from_slice(mpdu) }
    let fcs = crate::wifi::fcs(&b[at..]);
    b.extend_from_slice(&fcs.to_le_bytes());
    push(WIFI, info.at_us, info.dir, &b);
}

/// An Ethernet frame of an emulated network, without FCS.
pub(crate) fn ethernet(at_us: u64, dir: Direction, frame: &[u8]) { push(ETHERNET, at_us, dir, frame); }

/// An H4 packet between a host in firmware and its controller.
pub fn hci(at_us: u64, dir: Direction, h4: &[u8]) {
    let mut b = (if dir == Direction::ToDevice { 1u32 } else { 0 }).to_be_bytes().to_vec();
    b.extend_from_slice(h4);
    push(HCI, at_us, dir, &b);
}

/// A BLE link layer PDU (header and payload).
#[derive(Clone, Copy, Debug)]
pub struct BlePdu { pub at_us: u64, pub dir: Direction, pub channel: u8, pub phy: u8, pub access_address: u32, pub crc_init: u32,
                    /// in a connection: whether the central sent it
                    pub from_central: Option<bool>, pub rssi_dbm: i8 }

pub(crate) fn ble(p: BlePdu, pdu: &[u8]) {
    // the RF channel of a channel index: 37, 38, 39 are 2402, 2426 and 2480 MHz
    let rf = ((crate::ble::channel_mhz(p.channel) as u16 - 2402) / 2) as u8;
    let mut b = vec![rf, p.rssi_dbm as u8, 0, 0];
    b.extend_from_slice(&p.access_address.to_le_bytes());
    let kind = match p.from_central { None => 0u16, Some(true) => 2, Some(false) => 3 };
    // dewhitened, signal power valid, reference access address valid; the reader checks the CRC
    b.extend_from_slice(&(0x0001u16 | 0x0002 | 0x0010 | kind << 7 | if p.phy == 2 { 1 << 14 } else { 0 }).to_le_bytes());
    b.extend_from_slice(&p.access_address.to_le_bytes());
    b.extend_from_slice(pdu);
    b.extend_from_slice(&ble_crc24(p.crc_init, pdu));
    push(BLE, p.at_us, p.dir, &b);
}

/// The CRC of a link layer PDU in the order its octets go on air (Core v5.4 Vol 6 Part B 3.1.1):
/// x^24 + x^10 + x^9 + x^6 + x^4 + x^3 + x + 1 from `init`, over the PDU's bits least significant first.
pub fn ble_crc24(init: u32, pdu: &[u8]) -> [u8; 3] {
    let mut lfsr = init & 0xff_ffff;
    for byte in pdu {
        for i in 0..8 {
            let feedback = lfsr >> 23 ^ u32::from(byte >> i & 1);
            lfsr = lfsr << 1 & 0xff_ffff;
            if feedback & 1 != 0 { lfsr ^= 0x00_065b; }
        }
    }
    // the most significant bit goes first, into the least significant bit of the first octet
    [((lfsr >> 16) as u8).reverse_bits(), ((lfsr >> 8) as u8).reverse_bits(), (lfsr as u8).reverse_bits()]
}

/// CCMP encapsulation (IEEE 802.11-2020 12.5.3) of a data MPDU that has its CCMP header and room
/// for the MIC: the payload and MIC encrypted in place under the header's packet number.
pub fn ccmp_encrypt(mpdu: &[u8], key: &[u8; 16]) -> Vec<u8> {
    let fc = u16::from_le_bytes([mpdu[0], mpdu[1]]);
    let hdr = crate::wifi::data_header_len(fc);
    if mpdu.len() < hdr + 16 { return mpdu.to_vec(); }
    let qos = fc & 0x80 != 0;
    let tid = if qos { mpdu[24] & 0xf } else { 0 };
    // AAD (12.5.3.3.3): the frame control with the bits a retry may change (and, in QoS data, the
    // +HTC bit) masked, the addresses, the fragment number, the TID
    let masked = fc & !0x3870 & if qos { !0x8000 } else { 0xffff } | 0x4000;
    let mut aad = masked.to_le_bytes().to_vec();
    aad.extend_from_slice(&mpdu[4..22]);
    aad.extend_from_slice(&[mpdu[22] & 0xf, 0]);
    if qos { aad.extend_from_slice(&[tid, 0]); }
    // nonce (12.5.3.3.4): priority, A2, the packet number from its most significant octet
    let c = &mpdu[hdr..hdr + 8];
    let mut nonce = vec![tid];
    nonce.extend_from_slice(&mpdu[10..16]);
    nonce.extend_from_slice(&[c[7], c[6], c[5], c[4], c[1], c[0]]);
    let mut out = mpdu[..hdr + 8].to_vec();
    out.extend(esp_periph::crypto::aes_ccm_encrypt(key, &nonce, &aad, &mpdu[hdr + 8..mpdu.len() - 8], 8));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn hex(s: &str) -> Vec<u8> { let s: String = s.split_whitespace().collect(); (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect() }

    #[test]
    fn ccmp_matches_the_test_vectors_of_802_11i() {
        // P802.11i/D7.0 I.7.4 (now IEEE 802.11 annex J.6.4), test MPDUs 1 and 2, as FreeBSD has them:
        // https://github.com/freebsd/freebsd-src/blob/b3e7694832e81d7a904a10f525f8797b753bf0d3/tools/regression/net80211/ccmp/test_ccmp.c
        // (the later ones, QoS data with the Order bit, predate the rule that masks it)
        for (key, header, ccmp, plain, sent, fcs) in [
            ("c97c1f67ce371185514a8a19f2bdd52f", "0848c32c0fd2e128a57c5030f1844408abaea5b8fcba8033", "0ce700207697 03b5", "f8ba1a55d02f85ae967bb62fb6cda8eb7e78a050",
             "f3d0a2fe9a3dbf2342a643e43246e80c3c04d019 7845ce0b16f97623", "1d99f066"),
            ("8f7a053fa577a5597529272097a603d5", "38c06a51ea100c846850eec1762c88deaf2ee9f46a07e0cc", "ea9700a0bacbf331", "83a0634b5ed7627eb9df225e05740342de194117",
             "814b6965d05bf2b2ed38d4beb069fe82714a610b 542fbf8da06aa4ae", "253c4738"),
        ] {
            let mpdu = [hex(header), hex(ccmp), hex(plain), vec![0; 8]].concat();
            let got = ccmp_encrypt(&mpdu, &hex(key).try_into().unwrap());
            assert_eq!(got, [hex(header), hex(ccmp), hex(sent)].concat());
            assert_eq!(crate::wifi::fcs(&got).to_le_bytes()[..], hex(fcs)[..]);
        }
    }

    #[test]
    fn blocks_are_padded_and_carry_their_length_twice() {
        let b = packet(ETHERNET, 0x1_0000_0002, Direction::ToDevice, &[1, 2, 3, 4, 5]);
        assert_eq!(b.len() % 4, 0);
        assert_eq!(b[4..8], b[b.len() - 4..]);
        assert_eq!(b[12..20], [1, 0, 0, 0, 2, 0, 0, 0], "the timestamp's high half first");
    }

    #[test]
    fn frames_are_written_in_the_order_of_their_times() {
        #[derive(Clone, Default)]
        struct Shared(std::sync::Arc<Mutex<Vec<u8>>>);
        impl Write for Shared { fn write(&mut self, b: &[u8]) -> io::Result<usize> { self.0.lock().unwrap().extend_from_slice(b); Ok(b.len()) } fn flush(&mut self) -> io::Result<()> { Ok(()) } }
        let out = Shared::default();
        let mut w = Writer::new(Box::new(out.clone())).unwrap();
        for t in [300, 100, 200] { w.push(ETHERNET, t, Direction::ToDevice, &[0; 14]); }
        assert_eq!(out.0.lock().unwrap().len(), header().len(), "they wait for earlier ones");
        w.write_until(u64::MAX);
        let all = out.0.lock().unwrap().clone();
        let one = packet(ETHERNET, 100, Direction::ToDevice, &[0; 14]).len();
        let times: Vec<u32> = all[header().len()..].chunks(one).map(|p| u32::from_le_bytes(p[16..20].try_into().unwrap())).collect();
        assert_eq!(times, [100, 200, 300]);
    }
}
