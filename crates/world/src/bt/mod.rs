//! Bluetooth BR/EDR in the world (docs/world/bluetooth.md): a phone on the same medium as WiFi and
//! BLE that inquires, pages the device, runs the link as the master and speaks LMP, L2CAP, SDP,
//! RFCOMM (a serial port client), AVDTP with an SBC source (A2DP) and a minimal AVRCP above it.
//! The protocol stack is the world's own; the device runs its firmware's.
//!
//! The seam ([`BtAir`]) is the baseband's: a controller model asks whether an inquiry or a page
//! for it reaches its receiver in a scan window, answers an inquiry with its FHS (and EIR)
//! packet, and in a connection asks for the master's packet in a receive window and hands over
//! its own. Frequency hopping is not modelled (**guess**: both ends always meet on the hop the
//! spec gives them); whether a packet arrives is the medium's (RSSI and SNR, as for BLE's 1M
//! PHY: the same GFSK at 1 Msym/s, **guess** for the error curve of the longer packets).
//!
//! Timing (Core v5.4 Vol 2 Part B 2.2): the phone's native clock counts 312.5 µs half slots from
//! a phase drawn from the seed; it transmits in its even slots, the device answers in the odd
//! ones. Packet types, sizes and the FHS layout are RivieraWaves' (`co_bt_defines.h`, BB:6.5,
//! [PTN101x](https://github.com/CcrealB/PTN101x/blob/76cf7ce67cdf1fb9c81ca6d8be38d79d1edd544d/rw_ble/Src/modules/common/api/co_bt_defines.h)),
//! LMP the same IP's (`co_lmp.h`,
//! [RT-Thread](https://github.com/RT-Thread/rt-thread/blob/310cafd2029829f3d6b20ec559bef7a8026b56fc/bsp/n32/n32gxx_lxx/libraries/N32WB452_Firmware_Library/n32wb452_ble_driver/inc/co_lmp.h)).

use crate::clock::{Clock, SplitMix64};
use crate::radio::{Medium, Pos, Track};

pub mod host;
pub mod link;
pub mod safer;
pub mod sbc;

/// One slot.
pub const SLOT_US: u64 = 625;
/// The General Inquiry Access Code's LAP (`GIAC_LAP_*`, co_bt_defines.h).
pub const GIAC: u32 = 0x9E_8B33;

/// Packet types (BB:6.5, `*_TYPE` in co_bt_defines.h): the ACL ones of the basic rate.
pub const NULL: u8 = 0;
pub const POLL: u8 = 1;
pub const FHS: u8 = 2;
pub const DM1: u8 = 3;
pub const DH1: u8 = 4;
pub const DM3: u8 = 10;
pub const DH3: u8 = 11;
pub const DM5: u8 = 14;
pub const DH5: u8 = 15;

/// Logical link identifiers (BB:6.6.2): L2CAP continuation, L2CAP start, LMP.
pub const LLID_CONT: u8 = 1;
pub const LLID_START: u8 = 2;
pub const LLID_LMP: u8 = 3;

/// The slots a packet of `ptype` occupies.
pub fn slots(ptype: u8) -> u64 { match ptype { DM3 | DH3 => 3, DM5 | DH5 => 5, _ => 1 } }
/// The largest payload of an ACL packet type (`*_PACKET_SIZE`, co_bt_defines.h).
pub fn max_payload(ptype: u8) -> usize {
    match ptype { DM1 => 17, DH1 => 27, DM3 => 121, DH3 => 183, DM5 => 224, DH5 => 339, FHS => 18, _ => 0 }
}
/// The airtime of a packet: access code 72 bits, header 54, then the payload with its header
/// and CRC, the DM types with 2/3 FEC (BB:6.4, 6.5.4), at 1 µs a bit.
pub fn airtime_us(ptype: u8, payload: usize) -> u64 {
    let bits = match ptype {
        NULL | POLL => 0,
        FHS => 240,
        DM1 | DM3 | DM5 => ((8 * (payload + if ptype == DM1 { 1 } else { 2 } + 2)) as u64 * 3).div_ceil(20) * 15,
        _ => (8 * (payload + if ptype == DH1 { 1 } else { 2 } + 2)) as u64,
    };
    72 + 54 + bits
}

/// A baseband packet as the receiver decodes it: the packet header (BB:6.4) and, for the data
/// types, the payload header (BB:6.6.2) and the payload.
#[derive(Clone, Debug, PartialEq, Eq, emu_snap::Snap)]
pub struct Packet {
    pub lt_addr: u8,
    pub ptype: u8,
    pub flow: bool,
    pub arqn: bool,
    pub seqn: bool,
    pub llid: u8,
    pub pflow: bool,
    pub payload: Vec<u8>,
}
impl Packet {
    pub fn has_crc(&self) -> bool { !matches!(self.ptype, NULL | POLL) }
    pub fn describe(&self) -> String {
        let kind = match self.ptype { NULL => "NULL", POLL => "POLL", FHS => "FHS", DM1 => "DM1", DH1 => "DH1", DM3 => "DM3", DH3 => "DH3", DM5 => "DM5", DH5 => "DH5", _ => "?" };
        let mut s = format!("{kind} lt={} arqn={} seqn={} flow={}", self.lt_addr, self.arqn as u8, self.seqn as u8, self.flow as u8);
        if self.has_crc() {
            s += &format!(" llid={} len={} {}", self.llid, self.payload.len(), hex(&self.payload[..self.payload.len().min(24)]));
        }
        s
    }
}

pub fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect() }
/// A BD_ADDR as on air (least significant octet first) the way people write it.
pub fn addr_str(a: &[u8; 6]) -> String { a.iter().rev().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(":") }
pub fn parse_addr(s: &str) -> Result<[u8; 6], String> {
    let parts: Vec<_> = s.split(':').collect();
    if parts.len() != 6 { return Err(format!("{s}: expected XX:XX:XX:XX:XX:XX")); }
    let mut a = [0u8; 6];
    for (i, p) in parts.iter().enumerate() { a[5 - i] = u8::from_str_radix(p, 16).map_err(|_| format!("{s}: not an address"))?; }
    Ok(a)
}

/// The FHS payload (BB:6.5.1.4, `FHS_*_POS` in co_bt_defines.h), 144 bits least significant
/// first: parity 0-33, LAP 34-57, EIR 58, SR 60-61, SP 62-63, UAP 64-71, NAP 72-87, class of
/// device 88-111, LT_ADDR 112-114, CLK27-2 115-140, page scan mode 141-143.
#[derive(Clone, Debug, PartialEq, Eq, emu_snap::Snap)]
pub struct Fhs { pub addr: [u8; 6], pub class: u32, pub lt_addr: u8, pub clk27_2: u32, pub eir: bool }
impl Fhs {
    /// The 18 bytes. The parity bits (the BCH code of the LAP) are left 0: the receiving
    /// controller builds the access code from the LAP itself (`r_ld_util_bch_create`), **guess**
    /// that no software checks them.
    pub fn pack(&self) -> [u8; 18] {
        let mut b = [0u8; 18];
        let mut put = |pos: usize, len: usize, v: u64| for i in 0..len { if v >> i & 1 != 0 { b[(pos + i) / 8] |= 1 << ((pos + i) % 8); } };
        let lap = u64::from(self.addr[0]) | u64::from(self.addr[1]) << 8 | u64::from(self.addr[2]) << 16;
        put(34, 24, lap);
        put(58, 1, u64::from(self.eir));
        put(60, 2, 1);
        put(62, 2, 2);
        put(64, 8, u64::from(self.addr[3]));
        put(72, 16, u64::from(self.addr[4]) | u64::from(self.addr[5]) << 8);
        put(88, 24, u64::from(self.class));
        put(112, 3, u64::from(self.lt_addr));
        put(115, 26, u64::from(self.clk27_2));
        b
    }
    pub fn unpack(b: &[u8]) -> Option<Fhs> {
        if b.len() < 18 { return None; }
        let get = |pos: usize, len: usize| (0..len).fold(0u64, |v, i| v | (u64::from(b[(pos + i) / 8] >> ((pos + i) % 8) & 1)) << i);
        let (lap, uap, nap) = (get(34, 24), get(64, 8), get(72, 16));
        Some(Fhs { addr: [lap as u8, (lap >> 8) as u8, (lap >> 16) as u8, uap as u8, nap as u8, (nap >> 8) as u8],
            class: get(88, 24) as u32, lt_addr: get(112, 3) as u8, clk27_2: get(115, 26) as u32, eir: get(58, 1) != 0 })
    }
}

/// A page that reached the device in its page scan window: the master's ID at `id_us`, its FHS
/// (the master's address, the LT_ADDR it gives the device and its clock) at `fhs_us`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageHit { pub id_us: u64, pub fhs: [u8; 18], pub fhs_us: u64, pub rssi_dbm: i8 }

/// The air as a BR/EDR controller model sees it.
pub trait BtAir {
    /// The device scans for inquiries with access code `lap` from `from_us` until `to_us`: when
    /// an inquirer's ID packet that reaches it begins.
    fn bt_inquiry_scan(&mut self, _lap: u32, _from_us: u64, _to_us: u64) -> Option<u64> { None }
    /// The device answers an inquiry with its FHS packet at `at_us`, followed by an extended
    /// inquiry response.
    fn bt_inquiry_response(&mut self, _fhs: &[u8], _eir: Option<&[u8]>, _at_us: u64) {}
    /// The device scans for pages to its address from `from_us` until `to_us`.
    fn bt_page_scan(&mut self, _addr: &[u8; 6], _from_us: u64, _to_us: u64) -> Option<PageHit> { None }
    /// In the connection, the device listens from `from_us` until `to_us`: the master's packet
    /// that begins in the window and reaches it, with its start and RSSI.
    fn bt_acl_rx(&mut self, _from_us: u64, _to_us: u64) -> Option<(u64, Packet, i8)> { None }
    /// The device sends `packet` at `at_us`.
    fn bt_acl_tx(&mut self, _packet: &Packet, _at_us: u64) {}
}

/// The BR/EDR side of the world: the phone.
#[derive(Default, emu_snap::Snap)]
pub struct Bt {
    pub phone: Phone,
    seed: u64,
    loss: Option<SplitMix64>,
    /// what happened, for the run's log
    pub log: Vec<String>,
    /// `--debug bt`: every packet
    pub debug: bool,
}

/// The phone: its address, name, where it stands, what its baseband does.
#[derive(emu_snap::Snap)]
pub struct Phone {
    pub addr: [u8; 6],
    pub name: String,
    pub class: u32,
    pub at: Option<Track>,
    pub tx_dbm: f64,
    /// its clock's phase against the device's time and its value at time 0, half slots
    phase_us: u64,
    clk0: u64,
    pub mode: Mode,
    /// devices its inquiries found: address, class, name from the EIR
    pub found: Vec<([u8; 6], u32, String)>,
    pub link: Option<Box<link::Link>>,
    /// the PIN it pairs with, and the link keys it keeps (address, key)
    pub pin: Vec<u8>,
    pub keys: Vec<([u8; 6], [u8; 16])>,
    /// host commands waiting for the link (`bt spp`, `bt play ...`)
    pub pending: Vec<String>,
}
impl Default for Phone {
    fn default() -> Self {
        Phone { addr: [0x13, 0x71, 0xda, 0x7d, 0x1a, 0x00], name: "m5emu phone".into(), class: 0x5a_020c, at: None, tx_dbm: 4.0,
            phase_us: 0, clk0: 0, mode: Mode::Idle, found: Vec::new(), link: None, pin: b"1234".to_vec(), keys: Vec::new(), pending: Vec::new() }
    }
}

#[derive(Clone, Debug, PartialEq, emu_snap::Snap)]
pub enum Mode {
    Idle,
    /// sending ID trains with the GIAC until then
    Inquiry { until_us: u64 },
    /// paging (the device's address, or whoever page-scans) until then
    Page { target: Option<[u8; 6]>, until_us: u64 },
}

impl Bt {
    pub fn set_clock(&mut self, clock: &Clock) {
        self.seed = clock.seed ^ 0xb7ed_b7ed;
        let mut r = clock.stream(6, "bt-phone-clock");
        self.phone.phase_us = r.below(SLOT_US);
        self.phone.clk0 = r.below(1 << 27) & !3;
        self.loss = Some(clock.stream(6, "bt-loss"));
    }
    fn draw(&mut self) -> f64 {
        let r = self.loss.get_or_insert_with(|| Clock::default().stream(6, "bt-loss"));
        (r.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }
    /// The phone's native clock (half slots, 28 bits) at `t_us`.
    pub fn clk(&self, t_us: u64) -> u64 { (self.phone.clk0 + (t_us.saturating_sub(self.phone.phase_us)) * 2 / SLOT_US) & ((1 << 28) - 1) }
    /// The start of the phone's first even (transmit) slot at or after `t_us`.
    pub fn tx_slot_at_or_after(&self, t_us: u64) -> u64 {
        let p = &self.phone;
        let base = p.phase_us + ((p.clk0 >> 1) & 1) * SLOT_US; // where its slot count is even
        let t = t_us.max(base);
        let k = (t - base).div_ceil(2 * SLOT_US);
        base + k * 2 * SLOT_US
    }
    fn track(&mut self, medium: &Medium) -> Track {
        let device = medium.device.pos(0);
        *self.phone.at.get_or_insert_with(|| Track::at(Pos { x: device.x + 1.0, ..device }))
    }
    pub fn rssi(&mut self, medium: &Medium, now_us: u64) -> f64 {
        let t = self.track(medium);
        self.phone.tx_dbm - medium.path_loss_unshadowed_db(&t, now_us)
    }
    /// Whether a packet of `bits` reaches the other end at `now_us`.
    fn arrives(&mut self, medium: &Medium, bits: u64, now_us: u64) -> (bool, i8) {
        let rssi = self.rssi(medium, now_us);
        let snr = rssi - medium.noise_narrow_dbm(2441.0, 1.0, now_us);
        let len = (bits / 8).saturating_sub(8) as usize;
        let ok = self.draw() >= crate::ble::per(snr, len);
        (ok, rssi.round().clamp(-127.0, 20.0) as i8)
    }

    /// A guest reboot: the link is gone, the phone keeps its keys and place.
    pub fn device_reset(&mut self) {
        if self.phone.link.take().is_some() { self.log.push("link lost: the device restarted".into()); }
        self.phone.mode = Mode::Idle;
    }

    /// `bt ...` commands (docs/world/bluetooth.md):
    /// - `phone at X,Y`: where the phone stands (1 m from the device unless placed);
    /// - `inquire [SECONDS]`: inquiry with the GIAC (5 s), reporting what answers;
    /// - `pin DIGITS`: the PIN for legacy pairing (1234);
    /// - `connect [ADDR]`: page the device (or the given address) and set the link up;
    /// - `spp [TEXT]`, `send TEXT`: open the serial port profile's channel (found by SDP) and send a line;
    /// - `a2dp`: open an AVDTP stream to the device's SBC sink; `play tone HZ [SECONDS]` streams
    ///   a sine wave (opening the stream first), `stop` suspends it;
    /// - `disconnect`: end the link.
    pub fn command(&mut self, cmd: &str, medium: &Medium, now_us: u64) -> Result<String, String> {
        let w: Vec<&str> = cmd.split_whitespace().collect();
        match w.as_slice() {
            ["phone", "at", p] => {
                let (x, y) = p.split_once(',').ok_or("phone at X,Y")?;
                let pos = Pos::new(x.parse().map_err(|_| "X?")?, y.parse().map_err(|_| "Y?")?);
                match &mut self.phone.at { Some(t) => t.move_to(pos, 0.0, now_us), None => self.phone.at = Some(Track::at(pos)) }
                Ok(format!("the phone at {},{}", pos.x, pos.y))
            }
            ["inquire", rest @ ..] => {
                let secs: f64 = rest.first().map(|s| s.parse().map_err(|_| "inquire [SECONDS]")).transpose()?.unwrap_or(5.0);
                self.track(medium);
                self.phone.mode = Mode::Inquiry { until_us: now_us + (secs * 1e6) as u64 };
                self.phone.found.clear();
                Ok(format!("inquiry for {secs} s"))
            }
            ["pin", digits] => { self.phone.pin = digits.as_bytes().to_vec(); Ok(format!("PIN {digits}")) }
            ["connect", rest @ ..] => {
                if self.phone.link.is_some() { return Err("already connected".into()); }
                let target = rest.first().map(|a| parse_addr(a)).transpose()?;
                self.track(medium);
                self.phone.mode = Mode::Page { target, until_us: now_us + 5_120_000 };
                Ok(format!("paging {}", target.map_or("the device".into(), |a| addr_str(&a))))
            }
            ["disconnect"] => {
                let l = self.phone.link.as_mut().ok_or("not connected")?;
                l.detach(0x13);
                Ok("detaching".into())
            }
            [first, ..] if matches!(*first, "spp" | "send" | "a2dp" | "play" | "stop") => {
                let text = cmd.trim().to_string();
                match self.phone.link.as_mut() {
                    Some(l) if l.ready() => l.host.command(&text, now_us).map_err(|e| e.to_string()),
                    Some(_) | None => {
                        if self.phone.link.is_none() && !matches!(self.phone.mode, Mode::Page { .. }) {
                            self.track(medium);
                            self.phone.mode = Mode::Page { target: None, until_us: now_us + 5_120_000 };
                        }
                        self.phone.pending.push(text);
                        Ok("waiting for the link".into())
                    }
                }
            }
            _ => Err("bt phone at X,Y | inquire [S] | pin DIGITS | connect [ADDR] | spp | send TEXT | a2dp | play tone HZ [S] | stop | disconnect".into()),
        }
    }

    fn inquiring(&self, t_us: u64) -> bool { matches!(self.phone.mode, Mode::Inquiry { until_us } if t_us < until_us) }

    /// The inquiry's ID trains reach a scanner in `from..to` (BB:8.4): the phone sends two IDs a
    /// slot on the train's frequencies; the scanner hears the first at the start of the phone's
    /// first transmit slot in its window (**guess**: the train always covers the scan frequency).
    pub fn inquiry_scan(&mut self, medium: &Medium, lap: u32, from_us: u64, to_us: u64) -> Option<u64> {
        self.end_modes(from_us);
        if lap != GIAC || !self.inquiring(from_us) { return None; }
        let t = self.tx_slot_at_or_after(from_us);
        if t + 68 > to_us { return None; }
        let (ok, _) = self.arrives(medium, 68, t);
        ok.then_some(t)
    }
    pub fn inquiry_response(&mut self, medium: &Medium, fhs: &[u8], eir: Option<&[u8]>, at_us: u64) {
        if !self.inquiring(at_us) { return; }
        let (ok, rssi) = self.arrives(medium, 366, at_us);
        let Some(f) = Fhs::unpack(fhs).filter(|_| ok) else { return };
        if self.phone.found.iter().any(|(a, ..)| *a == f.addr) { return; }
        let name = eir.map(eir_name).unwrap_or_default();
        self.log.push(format!("inquiry: found {} class 0x{:06x} rssi {rssi} dBm{}", addr_str(&f.addr), f.class,
            if name.is_empty() { String::new() } else { format!(" name \"{name}\"") }));
        self.phone.found.push((f.addr, f.class, name));
    }

    pub fn page_scan(&mut self, medium: &Medium, addr: &[u8; 6], from_us: u64, to_us: u64) -> Option<PageHit> {
        self.end_modes(from_us);
        let Mode::Page { target, until_us } = self.phone.mode.clone() else { return None };
        if from_us >= until_us || target.is_some_and(|t| t != *addr) || self.phone.link.is_some() { return None; }
        // the page train's ID (BB:8.3.3) at the start of a transmit slot, the device's answer a
        // slot later, the FHS a slot after that (BB:8.3.3, figure 8.4), then the first POLL in
        // the new connection two slots after the FHS
        let id_us = self.tx_slot_at_or_after(from_us);
        if id_us + 68 > to_us { return None; }
        let (ok, rssi) = self.arrives(medium, 68, id_us);
        if !ok { return None; }
        let fhs_us = id_us + 2 * SLOT_US;
        let fhs = Fhs { addr: self.phone.addr, class: self.phone.class, lt_addr: 1, clk27_2: (self.clk(fhs_us) >> 2) as u32, eir: false };
        self.phone.mode = Mode::Idle;
        let key = self.phone.keys.iter().find(|(a, _)| a == addr).map(|(_, k)| *k);
        let mut l = link::Link::new(*addr, self.phone.addr, 1, fhs_us + 2 * SLOT_US, self.phone.pin.clone(), key, self.debug);
        for c in self.phone.pending.drain(..) { l.host.queue(c); }
        self.phone.link = Some(Box::new(l));
        self.log.push(format!("page: {} answered, FHS sent (LT_ADDR 1)", addr_str(addr)));
        Some(PageHit { id_us, fhs: fhs.pack(), fhs_us, rssi_dbm: rssi })
    }

    fn end_modes(&mut self, now_us: u64) {
        match self.phone.mode {
            Mode::Inquiry { until_us } if now_us >= until_us => {
                self.phone.mode = Mode::Idle;
                self.log.push(format!("inquiry complete: {} found", self.phone.found.len()));
            }
            Mode::Page { until_us, .. } if now_us >= until_us => {
                self.phone.mode = Mode::Idle;
                self.log.push("page timeout: no answer".into());
            }
            _ => {}
        }
    }

    /// The master's packet in the device's receive window: see [`link::Link::master_tx`].
    pub fn acl_rx(&mut self, medium: &Medium, from_us: u64, to_us: u64) -> Option<(u64, Packet, i8)> {
        let start = self.tx_slot_at_or_after(from_us);
        if start > to_us { return None; }
        let link = self.phone.link.as_mut()?;
        let packet = link.master_tx(start)?;
        let bits = airtime_us(packet.ptype, packet.payload.len());
        if self.debug { self.log.push(format!("phone tx {}: {}", start, packet.describe())); }
        let (ok, rssi) = self.arrives(medium, bits, start);
        self.flush_link_log();
        ok.then_some((start, packet, rssi))
    }
    pub fn acl_tx(&mut self, medium: &Medium, packet: &Packet, at_us: u64) {
        let bits = airtime_us(packet.ptype, packet.payload.len());
        let (ok, _) = self.arrives(medium, bits, at_us);
        if self.debug { self.log.push(format!("device tx {at_us}: {}{}", packet.describe(), if ok { "" } else { " (lost)" })); }
        if let Some(l) = self.phone.link.as_mut() { if ok { l.slave_rx(packet, at_us); } }
        self.flush_link_log();
    }
    fn flush_link_log(&mut self) {
        let Some(l) = self.phone.link.as_mut() else { return };
        self.log.append(&mut l.log);
        if let Some(key) = l.new_key.take() {
            self.phone.keys.retain(|(a, _)| *a != l.peer);
            self.phone.keys.push((l.peer, key));
        }
        if let Some(reason) = l.ended {
            self.log.push(format!("link ended: reason 0x{reason:02x}"));
            self.phone.link = None;
        }
    }
}

/// The local name in an extended inquiry response (Core v5.4 Vol 3 Part C 8: length, type 0x08
/// shortened or 0x09 complete local name, data).
pub fn eir_name(eir: &[u8]) -> String {
    let mut i = 0;
    while i + 1 < eir.len() {
        let len = eir[i] as usize;
        if len == 0 || i + 1 + len > eir.len() { break; }
        if matches!(eir[i + 1], 0x08 | 0x09) { return String::from_utf8_lossy(&eir[i + 2..i + 1 + len]).into_owned(); }
        i += 1 + len;
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fhs_packs_and_unpacks_its_fields() {
        let f = Fhs { addr: [0x03, 0x35, 0x4d, 0xc4, 0x0a, 0x24], class: 0x24_0404, lt_addr: 1, clk27_2: 0x123_4567, eir: true };
        let b = f.pack();
        assert_eq!(Fhs::unpack(&b), Some(f));
        // LAP from bit 34: 0x4d3503 << 2 in bytes 4..7
        assert_eq!(b[4] >> 2, 0x03 & 0x3f);
    }

    #[test]
    fn the_phone_transmits_in_its_even_slots() {
        let mut bt = Bt::default();
        bt.set_clock(&Clock::new(7, 0));
        let t = bt.tx_slot_at_or_after(10_000);
        assert!(t >= 10_000 && t < 10_000 + 2 * SLOT_US);
        assert_eq!(bt.clk(t) & 3, 0, "CLK1..0 = 00 at a master transmit slot");
        assert_eq!(bt.clk(t + SLOT_US) & 3, 2);
    }

    #[test]
    fn eir_names() {
        assert_eq!(eir_name(&[2, 1, 6, 5, 9, b'E', b'S', b'P', b'!', 0, 0]), "ESP!");
    }
}
