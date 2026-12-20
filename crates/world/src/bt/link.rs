//! The phone's end of an ACL link as the master: polling and the ARQ scheme of the baseband
//! (Core v5.4 Vol 2 Part B 7.6, 8.6), the link manager (Vol 2 Part C) with legacy pairing, and
//! the segmentation of L2CAP frames into baseband packets (Vol 2 Part B 6.6.2).
//!
//! LMP PDUs are laid out as RivieraWaves' `co_lmp.h` has them (opcodes, `struct lmp_*`,
//! [RT-Thread copy](https://github.com/RT-Thread/rt-thread/blob/310cafd2029829f3d6b20ec559bef7a8026b56fc/bsp/n32/n32gxx_lxx/libraries/N32WB452_Firmware_Library/n32wb452_ble_driver/inc/co_lmp.h)):
//! the first byte is the opcode shifted left by one with the transaction ID in bit 0 (0 for a
//! transaction the master began, 1 for the slave's).

use super::{host::Host, safer, Packet, DH1, DH3, DH5, DM1, LLID_CONT, LLID_LMP, LLID_START, NULL, POLL, SLOT_US};
use std::collections::VecDeque;

// LMP opcodes (`LMP_*_OPCODE`, co_lmp.h)
const NAME_REQ: u8 = 1;
const NAME_RES: u8 = 2;
const ACCEPTED: u8 = 3;
const NOT_ACCEPTED: u8 = 4;
const CLK_OFF_REQ: u8 = 5;
const CLK_OFF_RES: u8 = 6;
const DETACH: u8 = 7;
const IN_RAND: u8 = 8;
const COMB_KEY: u8 = 9;
const AU_RAND: u8 = 11;
const SRES: u8 = 12;
const ENC_MODE_REQ: u8 = 15;
const ENC_KEY_SIZE_REQ: u8 = 16;
const START_ENC_REQ: u8 = 17;
const STOP_ENC_REQ: u8 = 18;
const SWITCH_REQ: u8 = 19;
const SNIFF_REQ: u8 = 23;
const VER_REQ: u8 = 37;
const VER_RES: u8 = 38;
const FEATS_REQ: u8 = 39;
const FEATS_RES: u8 = 40;
const QOS: u8 = 41;
const QOS_REQ: u8 = 42;
const MAX_SLOT: u8 = 45;
const MAX_SLOT_REQ: u8 = 46;
const TIMING_ACCU_REQ: u8 = 47;
const TIMING_ACCU_RES: u8 = 48;
const SETUP_CMP: u8 = 49;
const HOST_CON_REQ: u8 = 51;
const SUPV_TO: u8 = 55;
const ESC4: u8 = 127;
// extended opcodes behind escape 4 (`LMP_*_EXTOPCODE`)
const ACCEPTED_EXT: u8 = 1;
const NOT_ACCEPTED_EXT: u8 = 2;
const FEATS_REQ_EXT: u8 = 3;
const FEATS_RES_EXT: u8 = 4;
const PING_REQ: u8 = 33;
const PING_RES: u8 = 34;

/// The phone's LMP features (`FEAT_*_BIT_POS`, co_bt_defines.h): 3- and 5-slot packets (0, 1),
/// encryption (2), slot offset (3), timing accuracy (4), RSSI (9), extended features (63). No
/// role switch, sniff, AFH, EDR or Secure Simple Pairing: the device pairs with a PIN.
const FEATURES: [u8; 8] = [0x1f, 0x02, 0, 0, 0, 0, 0, 0x80];

/// Error codes (Core v5.4 Vol 1 Part F): unknown LMP PDU, PIN or key missing, role change not
/// allowed, unsupported LMP feature, remote user terminated.
const ERR_UNKNOWN_PDU: u8 = 0x19;
const ERR_KEY_MISSING: u8 = 0x06;
const ERR_ROLE_CHANGE: u8 = 0x21;
const ERR_UNSUPPORTED: u8 = 0x1a;
const ERR_INVALID_PARAMETERS: u8 = 0x1e;

/// newconnectionTO (BB:8.3.3.1, 32 slots) and the default supervision timeout (0x7D00 slots).
const NEW_CONNECTION_TO_US: u64 = 32 * SLOT_US;
const DEFAULT_SUPERVISION_US: u64 = 0x7d00 * SLOT_US;

#[derive(emu_snap::Snap)]
pub struct Link {
    pub peer: [u8; 6],
    own: [u8; 6],
    pub lt_addr: u8,
    first_poll_us: u64,
    pub established: bool,
    last_heard_us: u64,
    last_tx_us: u64,
    supervision_us: u64,
    /// the poll interval (LMP_quality_of_service), slots
    tpoll: u64,
    /// slots the phone may use (LMP_max_slot from the device, or its accepted request)
    max_slots: u64,
    // ARQ (BB:7.6): the sequence bit of the next new packet, the packet waiting for its
    // acknowledgement, the ARQN to send, the SEQN of the last new packet from the device
    tx_seqn: bool,
    in_flight: Option<Packet>,
    rx_ack: bool,
    last_rx_seqn: Option<bool>,
    /// a transmission not answered yet (its start)
    awaiting: Option<u64>,
    /// the device's last packet carried data: poll again at once
    slave_active: bool,
    /// LMP PDUs waiting, then baseband fragments of L2CAP frames (LLID, payload)
    lmp_out: VecDeque<Vec<u8>>,
    acl_out: VecDeque<(u8, Vec<u8>)>,
    /// an L2CAP frame being reassembled
    rx_frame: Vec<u8>,
    // link manager state
    host_accepted: bool,
    setup_sent: bool,
    peer_setup: bool,
    pub peer_name: String,
    pin: Vec<u8>,
    key: Option<[u8; 16]>,
    kinit: Option<[u8; 16]>,
    lk_rand: [u8; 16],
    peer_lk_rand: Option<[u8; 16]>,
    au_rand: Option<[u8; 16]>,
    pairing: bool,
    pub encrypted: bool,
    rand_state: u64,
    pub host: Host,
    /// what happened, for the run's log; a new link key; the reason the link ended
    pub log: Vec<String>,
    pub new_key: Option<[u8; 16]>,
    pub ended: Option<u8>,
    detaching: Option<u8>,
    debug: bool,
}

impl Link {
    pub fn new(peer: [u8; 6], own: [u8; 6], lt_addr: u8, first_poll_us: u64, pin: Vec<u8>, key: Option<[u8; 16]>, debug: bool) -> Self {
        Link { peer, own, lt_addr, first_poll_us, established: false, last_heard_us: first_poll_us, last_tx_us: 0,
            supervision_us: DEFAULT_SUPERVISION_US, tpoll: 40, max_slots: 1, tx_seqn: false, in_flight: None, rx_ack: false,
            last_rx_seqn: None, awaiting: None, slave_active: false, lmp_out: VecDeque::new(), acl_out: VecDeque::new(),
            rx_frame: Vec::new(), host_accepted: false, setup_sent: false, peer_setup: false, peer_name: String::new(), pin, key,
            kinit: None, lk_rand: [0; 16], peer_lk_rand: None, au_rand: None, pairing: false, encrypted: false,
            rand_state: first_poll_us ^ 0x5eed_b7, host: Host::new(debug), log: Vec::new(), new_key: None, ended: None, detaching: None, debug }
    }
    /// Both link managers finished setting the link up: L2CAP may run.
    pub fn ready(&self) -> bool { self.setup_sent && self.peer_setup }
    /// LMP_detach; the link ends once the device has acknowledged it (Vol 2 Part C 4.1.11, **guess**:
    /// the 6 x Tpoll a master waits after the acknowledgement are not kept).
    pub fn detach(&mut self, reason: u8) { self.lmp(DETACH, 0, &[reason]); self.detaching = Some(reason); }

    fn rand16(&mut self) -> [u8; 16] {
        let mut r = crate::clock::SplitMix64::new(self.rand_state);
        self.rand_state = r.next_u64();
        let (a, b) = (r.next_u64(), r.next_u64());
        let mut o = [0u8; 16];
        o[..8].copy_from_slice(&a.to_le_bytes());
        o[8..].copy_from_slice(&b.to_le_bytes());
        o
    }

    /// What the phone sends in its transmit slot at `start_us`, if anything: the packet waiting
    /// for its acknowledgement again, the next one, or a POLL when one is due (every slot until
    /// the device first answers, right after a packet of the device's with data, else every
    /// Tpoll).
    pub fn master_tx(&mut self, start_us: u64) -> Option<Packet> {
        if self.ended.is_some() || start_us < self.first_poll_us { return None; }
        if !self.established && start_us > self.first_poll_us + NEW_CONNECTION_TO_US {
            self.log.push("no answer to the first POLL within newconnectionTO".into());
            self.ended = Some(0x04);
            return None;
        }
        if self.established && start_us > self.last_heard_us + self.supervision_us {
            self.ended = Some(0x08);
            return None;
        }
        if self.awaiting.take().is_some() { self.rx_ack = false; }
        if self.ready() {
            let backlog = self.tx_backlog();
            for frame in self.host.step(start_us, backlog) { self.queue_l2cap(&frame); }
            self.log.append(&mut self.host.log);
        }
        if self.in_flight.is_none() {
            if let Some(pdu) = self.lmp_out.pop_front() {
                self.in_flight = Some(self.data_packet(DM1, LLID_LMP, pdu));
            } else if let Some((llid, payload)) = self.acl_out.pop_front() {
                let ptype = [DH1, DH3, DH5].into_iter().find(|&t| super::max_payload(t) >= payload.len() && super::slots(t) <= self.max_slots).unwrap_or(DH1);
                self.in_flight = Some(self.data_packet(ptype, llid, payload));
            }
        }
        let packet = if let Some(p) = &mut self.in_flight {
            p.arqn = self.rx_ack;
            p.clone()
        } else if !self.established || self.slave_active || start_us >= self.last_tx_us + self.tpoll * SLOT_US {
            Packet { lt_addr: self.lt_addr, ptype: POLL, flow: true, arqn: self.rx_ack, seqn: false, llid: 0, pflow: true, payload: Vec::new() }
        } else {
            return None;
        };
        self.awaiting = Some(start_us);
        self.last_tx_us = start_us;
        Some(packet)
    }
    fn data_packet(&mut self, ptype: u8, llid: u8, payload: Vec<u8>) -> Packet {
        self.tx_seqn = !self.tx_seqn;
        Packet { lt_addr: self.lt_addr, ptype, flow: true, arqn: false, seqn: self.tx_seqn, llid, pflow: true, payload }
    }
    /// The slots the phone's packet in flight takes (the device answers after them).
    pub fn queue_l2cap(&mut self, frame: &[u8]) {
        let max = super::max_payload(if self.max_slots >= 5 { DH5 } else if self.max_slots >= 3 { DH3 } else { DH1 });
        for (i, chunk) in frame.chunks(max).enumerate() { self.acl_out.push_back((if i == 0 { LLID_START } else { LLID_CONT }, chunk.to_vec())); }
    }
    pub fn tx_backlog(&self) -> usize { self.acl_out.len() + usize::from(self.in_flight.is_some()) }

    /// The device's packet, in the slot after the phone's.
    pub fn slave_rx(&mut self, p: &Packet, at_us: u64) {
        if p.lt_addr != self.lt_addr { return; }
        self.awaiting = None;
        self.last_heard_us = at_us;
        if !self.established {
            self.established = true;
            self.log.push("connected: the device answered the first POLL".into());
            self.lmp(FEATS_REQ, 0, &FEATURES);
            self.lmp(VER_REQ, 0, &[8, 0xff, 0xff, 1, 0]);
            self.lmp(HOST_CON_REQ, 0, &[]);
        }
        if p.arqn && self.in_flight.take().is_some() && self.lmp_out.is_empty() {
            if let Some(reason) = self.detaching.take() { self.log.push("detached".into()); self.ended = Some(reason); }
        }
        if p.has_crc() && p.ptype != NULL {
            self.slave_active = true;
            self.rx_ack = true;
            if self.last_rx_seqn != Some(p.seqn) {
                self.last_rx_seqn = Some(p.seqn);
                match p.llid {
                    LLID_LMP => self.lmp_rx(&p.payload),
                    LLID_START => { self.rx_frame = p.payload.clone(); self.l2cap_complete(); }
                    LLID_CONT => { self.rx_frame.extend_from_slice(&p.payload); self.l2cap_complete(); }
                    _ => {}
                }
            }
        } else {
            self.slave_active = false;
        }
    }
    fn l2cap_complete(&mut self) {
        if self.rx_frame.len() < 4 { return; }
        let len = u16::from_le_bytes([self.rx_frame[0], self.rx_frame[1]]) as usize;
        if self.rx_frame.len() < 4 + len { return; }
        let frame = std::mem::take(&mut self.rx_frame);
        let out = self.host.l2cap_rx(&frame[..4 + len]);
        for f in out { self.queue_l2cap(&f); }
        self.log.append(&mut self.host.log);
    }

    fn lmp(&mut self, opcode: u8, tid: u8, params: &[u8]) {
        let mut pdu = vec![opcode << 1 | tid];
        pdu.extend_from_slice(params);
        if self.debug { self.log.push(format!("lmp tx {}", super::hex(&pdu))); }
        self.lmp_out.push_back(pdu);
    }
    fn lmp_ext(&mut self, ext: u8, tid: u8, params: &[u8]) {
        let mut p = vec![ext];
        p.extend_from_slice(params);
        self.lmp(ESC4, tid, &p);
    }

    /// An LMP PDU from the device.
    fn lmp_rx(&mut self, pdu: &[u8]) {
        let Some(&first) = pdu.first() else { return };
        let (op, tid, p) = (first >> 1, first & 1, &pdu[1..]);
        if self.debug { self.log.push(format!("lmp rx {}", super::hex(pdu))); }
        let byte = |i: usize| p.get(i).copied().unwrap_or(0);
        let rand = |p: &[u8]| -> [u8; 16] { std::array::from_fn(|i| p[i]) };
        // the PDUs that carry a 128-bit random number (IN_RAND, COMB_KEY, AU_RAND: Vol 2 Part C)
        // are refused when shorter, with Invalid LMP Parameters (error code 0x1E, Vol 1 Part F),
        // rather than read past their end
        if matches!(op, IN_RAND | COMB_KEY | AU_RAND) && p.len() < 16 {
            self.lmp(NOT_ACCEPTED, tid, &[op, ERR_INVALID_PARAMETERS]);
            return;
        }
        match op {
            NAME_REQ => {
                let name = b"m5emu phone";
                let off = byte(0) as usize;
                let mut frag = [0u8; 14];
                for (i, b) in name.iter().skip(off).take(14).enumerate() { frag[i] = *b; }
                let mut params = vec![off as u8, name.len() as u8];
                params.extend_from_slice(&frag);
                self.lmp(NAME_RES, tid, &params);
            }
            NAME_RES => {}
            ACCEPTED => match byte(0) {
                HOST_CON_REQ => {
                    self.host_accepted = true;
                    self.log.push("the device's host accepted the connection".into());
                    self.lmp(MAX_SLOT_REQ, 0, &[5]);
                    self.lmp(NAME_REQ, 0, &[0]);
                    self.send_setup();
                }
                MAX_SLOT_REQ => self.max_slots = 5,
                _ => {}
            },
            NOT_ACCEPTED => {
                self.log.push(format!("LMP {} not accepted: reason 0x{:02x}", byte(0), byte(1)));
                if byte(0) == HOST_CON_REQ { self.detach(0x13); }
            }
            CLK_OFF_REQ => self.lmp(CLK_OFF_RES, tid, &[0, 0]),
            DETACH => { self.log.push(format!("the device detached: reason 0x{:02x}", byte(0))); self.ended = Some(byte(0)); }
            IN_RAND => {
                // legacy pairing begun by the device: the initialization key from its IN_RAND,
                // the PIN and the address E22 takes (`safer::e22`), then the combination keys
                let kinit = safer::e22(&rand(p), &self.pin, &self.peer_e22_address());
                self.kinit = Some(kinit);
                self.pairing = true;
                self.log.push("pairing: the device sent IN_RAND, answering with the PIN".into());
                self.lmp(ACCEPTED, tid, &[IN_RAND]);
            }
            COMB_KEY => {
                let Some(kinit) = self.kinit else { self.lmp(NOT_ACCEPTED, tid, &[COMB_KEY, ERR_KEY_MISSING]); return };
                let c = rand(p);
                let peer_rand: [u8; 16] = std::array::from_fn(|i| c[i] ^ kinit[i]);
                self.peer_lk_rand = Some(peer_rand);
                self.lk_rand = self.rand16();
                let ours: [u8; 16] = std::array::from_fn(|i| self.lk_rand[i] ^ kinit[i]);
                self.lmp(COMB_KEY, tid, &ours);
                let (a, b) = (safer::e21(&peer_rand, &self.peer), safer::e21(&self.lk_rand, &self.own));
                let key: [u8; 16] = std::array::from_fn(|i| a[i] ^ b[i]);
                self.key = Some(key);
                self.new_key = Some(key);
                self.log.push("pairing: combination key computed".into());
            }
            AU_RAND => match self.key {
                Some(key) => {
                    let (sres, _aco) = safer::e1(&key, &rand(p), &self.own);
                    self.lmp(SRES, tid, &sres);
                    if self.pairing {
                        // mutual authentication after pairing: the phone verifies the device in turn
                        let r = self.rand16();
                        self.au_rand = Some(r);
                        self.lmp(AU_RAND, 0, &r);
                    }
                }
                None => self.lmp(NOT_ACCEPTED, tid, &[AU_RAND, ERR_KEY_MISSING]),
            },
            SRES => {
                if let (Some(key), Some(r)) = (self.key, self.au_rand.take()) {
                    let (sres, _) = safer::e1(&key, &r, &self.peer);
                    let ok = p.len() >= 4 && p[..4] == sres;
                    self.log.push(format!("pairing: the device's SRES {}", if ok { "matches: paired" } else { "does not match" }));
                    self.pairing = false;
                }
            }
            ENC_MODE_REQ | ENC_KEY_SIZE_REQ | STOP_ENC_REQ => self.lmp(ACCEPTED, tid, &[op]),
            START_ENC_REQ => {
                // E0 is not applied on this air (both ends are models): the link is marked encrypted
                self.encrypted = true;
                self.log.push("encryption on".into());
                self.lmp(ACCEPTED, tid, &[op]);
            }
            SWITCH_REQ => self.lmp(NOT_ACCEPTED, tid, &[op, ERR_ROLE_CHANGE]),
            SNIFF_REQ => self.lmp(NOT_ACCEPTED, tid, &[op, ERR_UNSUPPORTED]),
            VER_REQ => self.lmp(VER_RES, tid, &[8, 0xff, 0xff, 1, 0]),
            FEATS_REQ => self.lmp(FEATS_RES, tid, &FEATURES),
            VER_RES | FEATS_RES | MAX_SLOT => if op == MAX_SLOT { self.max_slots = u64::from(byte(0)).clamp(1, 5) },
            QOS => self.tpoll = u64::from(u16::from_le_bytes([byte(0), byte(1)])).clamp(6, 0x1000),
            QOS_REQ => {
                self.tpoll = u64::from(u16::from_le_bytes([byte(0), byte(1)])).clamp(6, 0x1000);
                self.lmp(ACCEPTED, tid, &[op]);
            }
            MAX_SLOT_REQ => self.lmp(ACCEPTED, tid, &[op]),
            TIMING_ACCU_REQ => self.lmp(TIMING_ACCU_RES, tid, &[250, 10]),
            SETUP_CMP => {
                self.peer_setup = true;
                self.log.push("the device's link manager completed the setup".into());
                self.send_setup();
            }
            HOST_CON_REQ => self.lmp(ACCEPTED, tid, &[op]),
            SUPV_TO => {
                let to = u16::from_le_bytes([byte(0), byte(1)]);
                self.supervision_us = if to == 0 { u64::MAX / 4 } else { u64::from(to) * SLOT_US };
            }
            // slot offset, AFH, auto and preferred rate, power: taken as they are
            52 | 60 | 35 | 36 | 31 | 32 | 33 | 34 => {}
            ESC4 => match byte(0) {
                FEATS_REQ_EXT => {
                    let page = byte(1);
                    let mut params = vec![FEATS_RES_EXT, page, 1];
                    params.extend_from_slice(&if page == 0 { FEATURES } else { [0; 8] });
                    self.lmp(ESC4, tid, &params);
                }
                PING_REQ => self.lmp_ext(PING_RES, tid, &[]),
                ACCEPTED_EXT | NOT_ACCEPTED_EXT | FEATS_RES_EXT | PING_RES => {}
                ext => self.lmp_ext(NOT_ACCEPTED_EXT, tid, &[ESC4, ext, ERR_UNKNOWN_PDU]),
            },
            _ => self.lmp(NOT_ACCEPTED, tid, &[op, ERR_UNKNOWN_PDU]),
        }
    }
    /// The phone completes its setup once the device's host accepted the connection.
    fn send_setup(&mut self) {
        if self.host_accepted && !self.setup_sent {
            self.setup_sent = true;
            self.lmp(SETUP_CMP, 0, &[]);
        }
        if self.ready() && !self.host.started {
            self.log.push("link set up: L2CAP may run".into());
            for f in self.host.start() { self.queue_l2cap(&f); }
        }
    }
    /// The address E22 augments the PIN with when the device sent IN_RAND: "If both devices have
    /// a variable PIN the BD_ADDR of the device that received IN_RAND shall be used", and with a
    /// fixed PIN on the device "the BD_ADDR of the other device" (Core v5.4 Vol 2 Part H 3.2.1):
    /// the phone's either way.
    fn peer_e22_address(&self) -> [u8; 6] { self.own }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEVICE: [u8; 6] = [3, 0x35, 0x4d, 0xc4, 0x0a, 0x24];
    const PHONE: [u8; 6] = [0x13, 0x71, 0xda, 0x7d, 0x1a, 0];

    fn device_packet(seqn: bool, llid: u8, payload: &[u8]) -> Packet {
        Packet { lt_addr: 1, ptype: DM1, flow: true, arqn: true, seqn, llid, pflow: true, payload: payload.to_vec() }
    }
    /// The phone's next LMP PDU, the device acknowledging each.
    fn next_lmp(l: &mut Link, t: &mut u64) -> Vec<u8> {
        for _ in 0..100 {
            *t += 2 * SLOT_US;
            if let Some(p) = l.master_tx(*t) {
                l.slave_rx(&Packet { ptype: NULL, payload: Vec::new(), ..device_packet(false, 0, &[]) }, *t + SLOT_US);
                if p.llid == LLID_LMP { return p.payload; }
            }
        }
        panic!("no LMP PDU");
    }

    #[test]
    fn the_first_poll_then_features_version_and_host_connection() {
        let mut l = Link::new(DEVICE, PHONE, 1, 10_000, b"1234".to_vec(), None, false);
        let p = l.master_tx(10_000).unwrap();
        assert_eq!(p.ptype, POLL);
        let mut t = 10_000;
        l.slave_rx(&Packet { ptype: NULL, payload: Vec::new(), ..device_packet(false, 0, &[]) }, t + SLOT_US);
        assert!(l.established);
        t += 2 * SLOT_US;
        let first = l.master_tx(t).unwrap();
        assert_eq!((first.ptype, first.seqn, first.llid), (DM1, true, LLID_LMP), "the first data packet has SEQN 1 (BB:7.6.2)");
        assert_eq!(first.payload[0], FEATS_REQ << 1);
        l.slave_rx(&device_packet(true, LLID_LMP, &[FEATS_RES << 1, 0xff, 0xff, 0x8f, 0xfe, 0xdb, 0xff, 0x7b, 0x87]), t + SLOT_US);
        assert_eq!(next_lmp(&mut l, &mut t)[0], VER_REQ << 1);
        assert_eq!(next_lmp(&mut l, &mut t)[0], HOST_CON_REQ << 1);
        l.slave_rx(&device_packet(false, LLID_LMP, &[ACCEPTED << 1, HOST_CON_REQ]), t + SLOT_US);
        l.slave_rx(&device_packet(true, LLID_LMP, &[SETUP_CMP << 1 | 1]), t + 3 * SLOT_US);
        let mut sent = Vec::new();
        for _ in 0..3 { sent.push(next_lmp(&mut l, &mut t)[0] >> 1); }
        assert_eq!(sent, [MAX_SLOT_REQ, NAME_REQ, SETUP_CMP]);
        assert!(sent.contains(&SETUP_CMP), "{sent:?}");
        assert!(l.ready());
    }

    #[test]
    fn a_short_random_number_is_refused() {
        let mut l = Link::new(DEVICE, PHONE, 1, 0, b"1234".to_vec(), None, false);
        l.established = true;
        for op in [IN_RAND, COMB_KEY, AU_RAND] {
            l.lmp_rx(&[op << 1 | 1, 7, 7, 7]);
            assert_eq!(l.lmp_out.pop_back().unwrap(), vec![NOT_ACCEPTED << 1 | 1, op, ERR_INVALID_PARAMETERS]);
        }
        assert!(l.kinit.is_none() && l.key.is_none());
    }

    /// Legacy pairing begun by the device (Vol 2 Part C 4.2.2.1): both ends reach the same
    /// combination key, and the device's SRES for the phone's AU_RAND checks.
    #[test]
    fn legacy_pairing_agrees_on_the_link_key() {
        let mut l = Link::new(DEVICE, PHONE, 1, 0, b"1234".to_vec(), None, false);
        l.established = true;
        let in_rand = [7u8; 16];
        l.lmp_rx(&[IN_RAND << 1 | 1, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7]);
        assert_eq!(l.lmp_out.pop_back().unwrap(), vec![ACCEPTED << 1 | 1, IN_RAND]);
        // the device: Kinit with the address of the one that received IN_RAND, its LK_RAND
        let kinit = safer::e22(&in_rand, b"1234", &PHONE);
        let dev_rand = [0x5a; 16];
        let mut comb = vec![COMB_KEY << 1 | 1];
        comb.extend((0..16).map(|i| dev_rand[i] ^ kinit[i]));
        l.lmp_rx(&comb);
        let ours = l.lmp_out.pop_back().unwrap();
        let phone_rand: [u8; 16] = std::array::from_fn(|i| ours[1 + i] ^ kinit[i]);
        let (a, b) = (safer::e21(&dev_rand, &DEVICE), safer::e21(&phone_rand, &PHONE));
        let key: [u8; 16] = std::array::from_fn(|i| a[i] ^ b[i]);
        assert_eq!(l.key, Some(key));
        // the device verifies the phone, then the phone the device
        let au = [9u8; 16];
        let mut pdu = vec![AU_RAND << 1 | 1];
        pdu.extend_from_slice(&au);
        l.lmp_rx(&pdu);
        let mut out: Vec<_> = l.lmp_out.drain(..).collect();
        let phone_au = out.pop().unwrap();
        let sres = out.pop().unwrap();
        assert_eq!(&sres[1..], &safer::e1(&key, &au, &PHONE).0);
        let r: [u8; 16] = phone_au[1..].try_into().unwrap();
        let mut reply = vec![SRES << 1];
        reply.extend_from_slice(&safer::e1(&key, &r, &DEVICE).0);
        l.lmp_rx(&reply);
        assert!(l.log.iter().any(|m| m.contains("matches: paired")), "{:?}", l.log);
    }
}
