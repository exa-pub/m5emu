//! The relay's end of a guest's TCP connection: the far host's TCP as the guest sees it, without
//! sockets (those are `nat`'s). It follows RFC 9293 and what a Linux host does where the RFC
//! leaves room, checked against a Linux kernel (`crates/world/tests/tcp`, `scripts/tcp-oracle.py`):
//!
//! - **Receiving**: a segment is trimmed to the window, what overlaps is taken once, what comes
//!   early waits for the hole before it (RFC 9293 3.10.7.4). Every second full segment is
//!   acknowledged, a single one after 40 ms (RFC 5681 4.2, Linux's `TCP_DELACK_MIN`), the first
//!   sixteen of a connection or after a pause, a hole, its filling and an unacceptable segment (a
//!   keepalive probe too) at once (`TCP_MAX_QUICKACKS`, `tcp_data_queue`).
//! - **Sending**: the guest's window and MSS, a congestion window (RFC 5681, 10 segments at first,
//!   RFC 6928), NewReno's recovery on three duplicate ACKs (RFC 6582), a retransmission timer from
//!   the measured round trip with Linux's bounds (RFC 6298; 1 s at first, 200 ms to 120 s) that
//!   doubles and gives up after 15 tries (`tcp_retries2`), 5 for the SYN-ACK
//!   (`tcp_synack_retries`), and probes of a shut window, an ACK one byte behind, on the same
//!   backed-off timer (`tcp_send_probe0`).
//! - **Resets and SYNs**: a RST counts only at the exact next sequence number, one elsewhere in the
//!   window and a SYN in a connection get a challenge ACK (RFC 5961).
//!
//! Without window scaling, SACK and timestamps: ESP-IDF's lwIP uses none of them by default
//! (`CONFIG_LWIP_WND_SCALE`, `CONFIG_LWIP_TCP_SACK_OUT`), and a guest that offers them gets a
//! host that does not.

use std::collections::VecDeque;
use crate::net::packet::{ethernet, ip_packet, transport_checksum, GATEWAY_MAC};

/// The largest segment the relay sends, and the MSS it announces: an Ethernet path's 1460.
pub const MSS: usize = 1460;
/// The MSS of a guest that announces none (RFC 9293 3.7.1).
const DEFAULT_MSS: usize = 536;
/// The receive window and buffer: the largest without window scaling.
pub const WINDOW: usize = 65_535;
/// The retransmission timeout before the first measurement and its bounds (RFC 6298 2.1; Linux
/// `TCP_TIMEOUT_INIT`, `TCP_RTO_MIN`, `TCP_RTO_MAX`).
const RTO_INIT_US: u64 = 1_000_000;
const RTO_MIN_US: u64 = 200_000;
const RTO_MAX_US: u64 = 120_000_000;
/// Linux's `tcp_retries2` and `tcp_synack_retries`.
const RETRIES: u32 = 15;
const SYN_ACK_RETRIES: u32 = 5;
/// Duplicate ACKs that trigger a fast retransmit (RFC 5681).
const DUP_ACKS: u32 = 3;
/// Segments in the initial congestion window (RFC 6928; Linux `TCP_INIT_CWND`).
const INITIAL_CWND: usize = 10;
/// How long an ACK of a single segment waits (Linux `TCP_DELACK_MIN`), and how many segments of a
/// new connection are acknowledged at once (`TCP_MAX_QUICKACKS`).
const DELAYED_ACK_US: u64 = 40_000;
const QUICK_ACKS: u32 = 16;

pub const FIN: u8 = 0x01;
pub const SYN: u8 = 0x02;
pub const RST: u8 = 0x04;
pub const PSH: u8 = 0x08;
pub const ACK: u8 = 0x10;

/// The ends of a connection: the guest's and the address it connected to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub struct Ends { pub guest_mac: [u8; 6], pub guest_ip: [u8; 4], pub guest_port: u16, pub dst_ip: [u8; 4], pub dst_port: u16 }

impl Ends {
    /// A segment from the far host to the guest, as an Ethernet frame. A SYN carries the MSS option.
    pub fn segment(&self, flags: u8, seq: u32, ack: u32, window: u16, data: &[u8]) -> Vec<u8> {
        let mut seg = Vec::with_capacity(24 + data.len());
        seg.extend_from_slice(&self.dst_port.to_be_bytes());
        seg.extend_from_slice(&self.guest_port.to_be_bytes());
        seg.extend_from_slice(&seq.to_be_bytes());
        seg.extend_from_slice(&ack.to_be_bytes());
        let syn = flags & SYN != 0;
        seg.extend_from_slice(&[if syn { 0x60 } else { 0x50 }, flags]);
        seg.extend_from_slice(&window.to_be_bytes());
        seg.extend_from_slice(&[0; 4]);
        if syn { seg.extend_from_slice(&[2, 4]); seg.extend_from_slice(&(MSS as u16).to_be_bytes()); }
        seg.extend_from_slice(data);
        let check = transport_checksum(&self.dst_ip, &self.guest_ip, 6, &seg);
        seg[16..18].copy_from_slice(&check.to_be_bytes());
        ethernet(&self.guest_mac, &GATEWAY_MAC, 0x0800, &ip_packet(6, &self.dst_ip, &self.guest_ip, &seg))
    }
    /// The reset that answers a segment of no connection (RFC 9293 3.5.2, group 1), none for a RST.
    pub fn refuse(&self, s: &Segment) -> Option<Vec<u8>> {
        if s.flags & RST != 0 { return None; }
        Some(if s.flags & ACK != 0 { self.segment(RST, s.ack, 0, 0, &[]) } else { self.segment(RST | ACK, 0, s.seq.wrapping_add(s.len()), 0, &[]) })
    }
}

/// A guest's segment, its header read.
#[derive(Clone, Copy, Debug)]
pub struct Segment<'a> { pub sport: u16, pub dport: u16, pub seq: u32, pub ack: u32, pub flags: u8, pub window: u16, pub options: &'a [u8], pub data: &'a [u8] }

impl<'a> Segment<'a> {
    pub fn parse(seg: &'a [u8]) -> Option<Self> {
        if seg.len() < 20 { return None; }
        let off = ((seg[12] >> 4) as usize) * 4;
        if off < 20 || off > seg.len() { return None; }
        let w = |i: usize| u16::from_be_bytes([seg[i], seg[i + 1]]);
        let d = |i: usize| u32::from_be_bytes([seg[i], seg[i + 1], seg[i + 2], seg[i + 3]]);
        Some(Segment { sport: w(0), dport: w(2), seq: d(4), ack: d(8), flags: seg[13], window: w(14), options: &seg[20..off], data: &seg[off..] })
    }
    /// The sequence space it takes.
    fn len(&self) -> u32 { self.data.len() as u32 + u32::from(self.flags & SYN != 0) + u32::from(self.flags & FIN != 0) }
    /// The MSS option, or the default without one.
    fn mss(&self) -> usize {
        let (o, mut i) = (self.options, 0);
        while i < o.len() {
            match o[i] {
                0 => break,
                1 => i += 1,
                2 if i + 4 <= o.len() && o[i + 1] == 4 => return u16::from_be_bytes([o[i + 2], o[i + 3]]).max(64) as usize,
                _ => { let l = *o.get(i + 1).unwrap_or(&0) as usize; if l < 2 { break; } i += l; }
            }
        }
        DEFAULT_MSS
    }
}

/// `a` is before `b` in sequence space.
fn before(a: u32, b: u32) -> bool { (a.wrapping_sub(b) as i32) < 0 }

/// A segment sent and not acknowledged.
#[derive(Clone, Debug, emu_snap::Snap)]
struct Sent { seq: u32, flags: u8, data: Vec<u8>, at_us: u64, again: bool, lost: bool }
impl Sent {
    fn len(&self) -> usize { self.data.len() + usize::from(self.flags & (SYN | FIN) != 0) }
}

/// What a segment or a timer did to the connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fate { Goes, Reset, TimedOut }

#[derive(emu_snap::Snap)]
pub struct Conn {
    pub ends: Ends,
    /// what the guest sent, in order, until the host's socket takes it
    pub received: VecDeque<u8>,
    /// the guest's FIN is in: `received` is the last of its data
    pub guest_done: bool,
    /// the relay's FIN went
    pub finished: bool,
    /// the relay's FIN went before the guest's came: the guest's is answered from TIME-WAIT
    pub active_close: bool,
    our_seq: u32,
    guest_seq: u32,
    /// segments past a hole, by sequence number: data and a FIN after it
    early: Vec<(u32, Vec<u8>, bool)>,
    guest_window: u16,
    /// the largest window the guest told
    max_window: u16,
    /// the segment the guest's window came from (SND.WL1, SND.WL2)
    window_seq: u32,
    window_ack: u32,
    mss: usize,
    unacked: VecDeque<Sent>,
    /// the congestion window and slow start threshold, bytes
    cwnd: usize,
    ssthresh: usize,
    dup_acks: u32,
    /// recovery ends when everything sent before it is acknowledged
    recover: Option<u32>,
    srtt_us: u64,
    rttvar_us: u64,
    /// the retransmission timeout: doubled each time it runs out, measured anew only from a segment
    /// sent once (RFC 6298 5.5, 5.7)
    rto_us: u64,
    /// the retransmission or window probe timer, and how often it ran out in a row
    timer_at_us: Option<u64>,
    backoff: u32,
    /// the ACK and window last told the guest, when a delayed ACK is due, ACKs still sent at once
    acked: u32,
    told_window: u16,
    ack_at_us: Option<u64>,
    quick_acks: u32,
    last_text_us: u64,
    /// the largest segment the guest sent: what counts as a full one
    guest_mss: usize,
}

impl Conn {
    /// The connection a SYN asks for; `syn_ack` answers it once the host is connected.
    pub fn new(ends: Ends, iss: u32, syn: &Segment) -> Self {
        let mss = syn.mss().min(MSS);
        Conn { ends, received: VecDeque::new(), guest_done: false, finished: false, active_close: false, our_seq: iss, guest_seq: syn.seq.wrapping_add(1), early: Vec::new(),
               guest_window: syn.window, max_window: syn.window, window_seq: syn.seq, window_ack: 0, mss, unacked: VecDeque::new(), cwnd: INITIAL_CWND * mss, ssthresh: usize::MAX, dup_acks: 0,
               recover: None, srtt_us: 0, rttvar_us: 0, rto_us: RTO_INIT_US, timer_at_us: None, backoff: 0, acked: syn.seq.wrapping_add(1), told_window: WINDOW as u16, ack_at_us: None,
               quick_acks: QUICK_ACKS, last_text_us: 0, guest_mss: DEFAULT_MSS }
    }
    pub fn handshake_pending(&self) -> bool { self.unacked.front().is_some_and(|s| s.flags & SYN != 0) }
    pub fn all_acked(&self) -> bool { self.unacked.is_empty() }
    fn in_flight(&self) -> usize { self.unacked.iter().map(Sent::len).sum() }
    fn window(&self) -> u16 { (WINDOW - self.received.len()) as u16 }
    /// The next sequence number a new connection of the same ends must come after (TIME-WAIT).
    pub fn accepts_syn_after(&self, syn: &Segment) -> bool { before(self.guest_seq, syn.seq) }
    /// A retransmitted SYN of this connection.
    pub fn same_syn(&self, syn: &Segment) -> bool { syn.seq.wrapping_add(1) == self.guest_seq }

    /// An ACK of everything taken in, telling the window.
    pub fn ack(&mut self) -> Vec<u8> {
        self.acked = self.guest_seq;
        self.told_window = self.window();
        self.ack_at_us = None;
        self.ends.segment(ACK, self.our_seq, self.guest_seq, self.told_window, &[])
    }
    pub fn reset(&self) -> Vec<u8> { self.ends.segment(RST | ACK, self.our_seq, self.guest_seq, 0, &[]) }

    fn emit(&mut self, flags: u8, seq: u32, data: &[u8]) -> Vec<u8> {
        self.acked = self.guest_seq;
        self.told_window = self.window();
        self.ack_at_us = None;
        self.ends.segment(flags | ACK, seq, self.guest_seq, self.told_window, data)
    }
    fn send(&mut self, flags: u8, data: Vec<u8>, now_us: u64) -> Vec<u8> {
        let seq = self.our_seq;
        let frame = self.emit(flags, seq, &data);
        let sent = Sent { seq, flags, data, at_us: now_us, again: false, lost: false };
        self.our_seq = seq.wrapping_add(sent.len() as u32);
        if self.unacked.is_empty() { self.backoff = 0; self.timer_at_us = Some(now_us + self.rto_us); }
        self.unacked.push_back(sent);
        frame
    }
    pub fn syn_ack(&mut self, now_us: u64) -> Vec<u8> { self.send(SYN, Vec::new(), now_us) }
    /// The SYN-ACK again, for a SYN the guest sent again.
    fn repeat_syn_ack(&mut self, now_us: u64) -> Option<Vec<u8>> {
        let s = self.unacked.front_mut().filter(|s| s.flags & SYN != 0)?;
        s.again = true;
        let seq = s.seq;
        self.timer_at_us = Some(now_us + self.rto_us);
        Some(self.emit(SYN, seq, &[]))
    }
    pub fn data(&mut self, data: Vec<u8>, now_us: u64) -> Vec<u8> { self.send(PSH, data, now_us) }
    pub fn finish(&mut self, now_us: u64) -> Vec<u8> {
        self.finished = true;
        self.active_close = !self.guest_done;
        self.send(FIN, Vec::new(), now_us)
    }
    /// The largest segment for the guest: its MSS, at most half the largest window it told when that
    /// is above 536 (Linux `tcp_bound_to_half_wnd`: a guest with a window of one segment would
    /// otherwise be sent one at a time).
    fn segment_size(&self) -> usize {
        let w = usize::from(self.max_window);
        let bound = if w > DEFAULT_MSS { w / 2 } else { w };
        if bound > 0 { self.mss.min(bound.max(48)) } else { self.mss }
    }
    /// How much new data may go now in one segment: what the guest's and the congestion window
    /// leave, at most `segment_size`; the last bytes of a window wait for what is in flight rather
    /// than going as a small segment (RFC 9293 3.8.6.2.1).
    pub fn room(&self) -> usize {
        if self.finished || self.handshake_pending() || self.unacked.iter().any(|s| s.lost) { return 0; }
        let (flight, size) = (self.in_flight(), self.segment_size());
        let n = usize::from(self.guest_window).saturating_sub(flight).min(size);
        if flight > 0 && (n < size || flight + n > self.cwnd) { 0 } else { n }
    }

    /// Lost segments that may go again now.
    fn resend(&mut self, now_us: u64, out: &mut Vec<Vec<u8>>) {
        let mut flight: usize = self.unacked.iter().filter(|s| !s.lost).map(Sent::len).sum();
        for i in 0..self.unacked.len() {
            if !self.unacked[i].lost { continue; }
            let len = self.unacked[i].len();
            if flight > 0 && flight + len > self.cwnd { break; }
            flight += len;
            let s = &mut self.unacked[i];
            (s.lost, s.again, s.at_us) = (false, true, now_us);
            let (flags, seq, data) = (s.flags, s.seq, s.data.clone());
            out.push(self.emit(flags, seq, &data));
        }
    }

    fn measure(&mut self, rtt_us: u64) {
        // RFC 6298 2.2, 2.3
        if self.srtt_us == 0 { self.srtt_us = rtt_us.max(1); self.rttvar_us = rtt_us / 2; }
        else {
            self.rttvar_us = (3 * self.rttvar_us + self.srtt_us.abs_diff(rtt_us)) / 4;
            self.srtt_us = ((7 * self.srtt_us + rtt_us) / 8).max(1);
        }
        self.rto_us = (self.srtt_us + (4 * self.rttvar_us).max(RTO_MIN_US)).min(RTO_MAX_US);
    }

    /// An acceptable ACK of `s`.
    fn on_ack(&mut self, s: &Segment, now_us: u64, out: &mut Vec<Vec<u8>>) {
        let una = self.our_seq.wrapping_sub(self.in_flight() as u32);
        let update = before(self.window_seq, s.seq) || self.window_seq == s.seq && !before(s.ack, self.window_ack);
        let old_window = self.guest_window;
        if !before(s.ack, una) && update { self.guest_window = s.window; self.max_window = self.max_window.max(s.window); self.window_seq = s.seq; self.window_ack = s.ack; }
        if before(una, s.ack) {
            let handshake = self.handshake_pending();
            let mut left = s.ack.wrapping_sub(una) as usize;
            let acked = left - usize::from(handshake);
            let mut rtt = None;
            while left > 0 {
                let Some(first) = self.unacked.front_mut() else { break };
                let n = first.len();
                if left < n { first.data.drain(..left); first.seq = s.ack; break; }
                left -= n;
                // Karn: no measurement from a segment sent twice
                rtt = (!first.again).then(|| now_us.saturating_sub(first.at_us));
                self.unacked.pop_front();
            }
            if let Some(r) = rtt { self.measure(r); }
            self.backoff = 0;
            self.dup_acks = 0;
            match self.recover {
                Some(end) if before(s.ack, end) => {
                    // a partial ACK: the next hole is lost too (RFC 6582 3.2)
                    if let Some(f) = self.unacked.front_mut() { if !f.again { f.lost = true; } }
                    self.cwnd = self.cwnd.saturating_sub(acked).max(self.mss) + self.mss;
                }
                Some(_) => { self.recover = None; self.cwnd = self.ssthresh.max(self.mss); }
                None if self.cwnd < self.ssthresh => self.cwnd += acked,
                None => self.cwnd += (self.mss * self.mss / self.cwnd).max(1),
            }
            self.cwnd = self.cwnd.min(4 * WINDOW);
            self.timer_at_us = (!self.unacked.is_empty()).then(|| now_us + self.rto_us);
            self.resend(now_us, out);
        } else if s.ack == una && s.data.is_empty() && s.flags & FIN == 0 && s.window == old_window && !self.unacked.is_empty() {
            self.dup_acks += 1;
            if self.dup_acks == DUP_ACKS && self.recover.is_none() {
                self.ssthresh = (self.in_flight() / 2).max(2 * self.mss);
                self.cwnd = self.ssthresh + 3 * self.mss;
                self.recover = Some(self.our_seq);
                let first = self.unacked.front_mut().expect("a segment in flight");
                (first.again, first.at_us) = (true, now_us);
                let (flags, seq, data) = (first.flags, first.seq, first.data.clone());
                out.push(self.emit(flags, seq, &data));
                self.timer_at_us = Some(now_us + self.rto_us);
            } else if self.dup_acks > DUP_ACKS && self.recover.is_some() { self.cwnd += self.mss; }
        }
    }

    /// Take in the text of an acceptable segment: true when it is to be acknowledged at once.
    fn take(&mut self, s: &Segment) -> bool {
        let (mut seq, mut data, mut fin) = (s.seq, s.data, s.flags & FIN != 0);
        // what was received already
        if before(seq, self.guest_seq) {
            let old = (self.guest_seq.wrapping_sub(seq) as usize).min(data.len());
            data = &data[old..];
            seq = seq.wrapping_add(old as u32);
            if before(seq, self.guest_seq) { return true; }
        }
        // what the window has no room for, and then not the FIN after it
        let end = self.guest_seq.wrapping_add(WINDOW as u32 - self.received.len() as u32);
        let room = end.wrapping_sub(seq) as usize;
        if data.len() > room { data = &data[..room]; fin = false; }
        if data.is_empty() && !fin { return true; }
        if seq != self.guest_seq {
            let at = self.early.partition_point(|(q, _, _)| before(*q, seq));
            // copies of a segment, or a guest that fills the window with tiny ones, take no more room
            if self.early.get(at).is_some_and(|(q, d, _)| *q == seq && d.len() >= data.len()) || self.early.len() >= 256 { return true; }
            self.early.insert(at, (seq, data.to_vec(), fin));
            return true;
        }
        // (a FIN that ends the connection too: Linux `tcp_fin` in FIN-WAIT)
        let quick = !self.early.is_empty() || fin && self.finished;
        self.append(data, fin);
        while !self.guest_done && self.early.first().is_some_and(|(q, _, _)| !before(self.guest_seq, *q)) {
            let (q, d, fin) = self.early.remove(0);
            let old = self.guest_seq.wrapping_sub(q) as usize;
            if old < d.len() || fin && old == d.len() { self.append(&d[old..], fin); }
        }
        if self.guest_done { self.early.clear(); }
        quick
    }
    fn append(&mut self, data: &[u8], fin: bool) {
        self.received.extend(data);
        self.guest_seq = self.guest_seq.wrapping_add(data.len() as u32 + u32::from(fin));
        self.guest_done |= fin;
    }

    /// A segment of the guest's on this connection, whose SYN-ACK has gone (RFC 9293 3.10.7.4).
    pub fn segment_in(&mut self, s: &Segment, now_us: u64, out: &mut Vec<Vec<u8>>) -> Fate {
        let window = WINDOW as u32 - self.received.len() as u32;
        let offset = s.seq.wrapping_sub(self.guest_seq);
        let len = s.len();
        // some of it lies in the window; at its left edge without text too, and with a shut window
        let last = s.seq.wrapping_add(len.max(1) - 1);
        let acceptable = if len == 0 { offset == 0 || offset < window } else { offset < window || last.wrapping_sub(self.guest_seq) < window };
        if s.flags & RST != 0 {
            if offset == 0 { return Fate::Reset; }
            if offset < window { out.push(self.ack()); }                                  // RFC 5961 3.2
            return Fate::Goes;
        }
        if s.flags & SYN != 0 {
            // the guest's SYN again; or it started over: the ACK makes it reset this connection (RFC 5961 4.2)
            let answer = if self.same_syn(s) { self.repeat_syn_ack(now_us) } else { None };
            out.push(match answer { Some(f) => f, None => self.ack() });
            return Fate::Goes;
        }
        if !acceptable {
            // with the window shut the ACK of a probe still counts
            if s.flags & ACK != 0 && offset == 0 && window == 0 && !before(self.our_seq, s.ack) { self.on_ack(s, now_us, out); }
            out.push(self.ack());
            return Fate::Goes;
        }
        if s.flags & ACK == 0 { return Fate::Goes; }
        if before(self.our_seq, s.ack) {
            // it acknowledges what was never sent: a reset during the handshake; later Linux drops it
            // in silence, where RFC 9293 has an ACK
            if self.handshake_pending() { out.extend(self.ends.refuse(s)); }
            return Fate::Goes;
        }
        self.on_ack(s, now_us, out);
        if self.handshake_pending() || self.guest_done { if len > 0 && self.guest_done { out.push(self.ack()); } return Fate::Goes; }
        if len > 0 {
            self.guest_mss = self.guest_mss.max(s.data.len());
            // after a pause the guest starts slowly again: its segments are acknowledged at once
            // (Linux `tcp_event_data_recv`)
            if now_us.saturating_sub(self.last_text_us) > self.rto_us { self.quick_acks = QUICK_ACKS; }
            self.last_text_us = now_us;
            let now = self.take(s);
            let waiting = self.guest_seq.wrapping_sub(self.acked) as usize;
            if self.quick_acks > 0 && !(self.guest_done && !now) { self.quick_acks -= 1; out.push(self.ack()); }
            else if now || waiting > self.guest_mss { out.push(self.ack()); }
            else { self.ack_at_us.get_or_insert(now_us + DELAYED_ACK_US); }
        }
        Fate::Goes
    }

    /// The host's socket took some of `received`: tell the guest once the window it knows is less
    /// than half of the one there is (Linux `tcp_cleanup_rbuf`).
    pub fn window_update(&mut self) -> Option<Vec<u8>> {
        let known = usize::from(self.told_window).saturating_sub(self.guest_seq.wrapping_sub(self.acked) as usize);
        (!self.guest_done && usize::from(self.window()) >= 2 * known.max(1)).then(|| self.ack())
    }

    fn back_off(&mut self, now_us: u64) {
        self.backoff += 1;
        self.rto_us = (2 * self.rto_us).min(RTO_MAX_US);
        self.timer_at_us = Some(now_us + self.rto_us);
    }
    /// The timers up to `now_us`: delayed ACK, retransmission, window probe.
    pub fn timers(&mut self, now_us: u64, out: &mut Vec<Vec<u8>>) -> Fate {
        if self.ack_at_us.is_some_and(|t| now_us >= t) { let f = self.ack(); out.push(f); }
        if self.unacked.is_empty() {
            // a shut window is probed; `send` starts the timer anew once it is open
            if self.guest_window != 0 || self.finished { self.timer_at_us = None; self.backoff = 0; return Fate::Goes; }
            let at = *self.timer_at_us.get_or_insert(now_us + self.rto_us);
            if now_us >= at {
                // a guest that keeps its window shut says nothing about the path: the timeout itself stays
                self.backoff += 1;
                self.timer_at_us = Some(now_us + (self.rto_us << self.backoff.min(16)).min(RTO_MAX_US));
                out.push(self.ends.segment(ACK, self.our_seq.wrapping_sub(1), self.guest_seq, self.window(), &[]));
            }
            return Fate::Goes;
        }
        if self.timer_at_us.is_some_and(|t| now_us >= t) {
            self.back_off(now_us);
            if self.backoff > if self.handshake_pending() { SYN_ACK_RETRIES } else { RETRIES } { return Fate::TimedOut; }
            // RFC 5681 3.1, 5: everything in flight is taken for lost, one segment goes
            if self.backoff == 1 { self.ssthresh = (self.in_flight() / 2).max(2 * self.mss); }
            self.cwnd = self.mss;
            self.recover = None;
            self.dup_acks = 0;
            for s in &mut self.unacked { s.lost = true; }
        }
        self.resend(now_us, out);
        Fate::Goes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SplitMix64;

    const ENDS: Ends = Ends { guest_mac: [2; 6], guest_ip: [10, 0, 2, 15], guest_port: 1234, dst_ip: [10, 0, 2, 101], dst_port: 80 };
    fn seg(seq: u32, ack: u32, flags: u8, data: &[u8]) -> Segment<'_> { Segment { sport: 1234, dport: 80, seq, ack, flags, window: 20_000, options: &[], data } }
    /// Sequence numbers that wrap on the way, in both directions.
    fn open() -> Conn {
        let mut c = Conn::new(ENDS, u32::MAX - 5000, &Segment { options: &[2, 4, 5, 0xa0], ..seg(u32::MAX - 3000, 0, SYN, &[]) });
        c.syn_ack(0);
        c.segment_in(&seg(u32::MAX - 2999, u32::MAX - 4999, ACK, &[]), 0, &mut Vec::new());
        assert!(!c.handshake_pending());
        c
    }
    fn byte(i: usize) -> u8 { (i * 7 + i / 251) as u8 }

    #[test]
    fn what_the_guest_sends_arrives_once_and_in_order_however_its_segments_overlap() {
        for seed in 0..200 {
            let mut rng = SplitMix64::new(seed);
            let (mut c, mut out, mut host) = (open(), Vec::new(), Vec::new());
            let text: Vec<u8> = (0..60_000).map(byte).collect();
            let first = u32::MAX - 2999;
            let mut t = 0;
            while host.len() < text.len() {
                t += 1000;
                // anywhere around what is in already, any length; now and then the next bytes
                let at = if rng.below(4) == 0 { host.len() } else { (host.len() as u64 + rng.below(30_000)).saturating_sub(5000) as usize }.min(text.len() - 1);
                let end = (at + 1 + rng.below(1440) as usize).min(text.len());
                let fin = if end == text.len() { FIN } else { 0 };
                assert_eq!(c.segment_in(&seg(first.wrapping_add(at as u32), u32::MAX - 4999, ACK | fin, &text[at..end]), t, &mut out), Fate::Goes);
                // the host's socket takes what it likes
                let n = rng.below(c.received.len() as u64 + 1) as usize;
                host.extend(c.received.drain(..n));
                assert!(c.early.iter().map(|(_, d, _)| d.len()).sum::<usize>() <= 256 * 1440 && c.received.len() <= WINDOW);
            }
            assert_eq!(host, text);
            assert!(c.guest_done);
        }
    }

    #[test]
    fn what_the_host_sends_arrives_over_a_lossy_path() {
        for seed in 0..50 {
            let mut rng = SplitMix64::new(seed);
            let mut c = open();
            let (mut sent, mut got, mut t) = (0usize, 0usize, 0u64);
            let total = 100_000;
            let base = u32::MAX - 4999;
            while got < total + 1 {
                t += 5000;
                assert!(t < 4_000_000_000, "seed {seed}: stuck at {got} of {total}");
                let mut frames = Vec::new();
                while c.room() > 0 && sent < total { let n = c.room().min(total - sent); frames.push(c.data((sent..sent + n).map(byte).collect(), t)); sent += n; }
                if sent == total && !c.finished { frames.push(c.finish(t)); }
                assert_eq!(c.timers(t, &mut frames), Fate::Goes);
                // a fifth of the segments and of the ACKs are lost
                let mut i = 0;
                while i < frames.len() {
                    let f = frames[i].clone(); i += 1;
                    if rng.below(5) == 0 { continue; }
                    let s = Segment::parse(&f[34..]).unwrap();
                    let at = s.seq.wrapping_sub(base) as usize;
                    if at == got { for (k, b) in s.data.iter().enumerate() { assert_eq!(*b, byte(at + k)); } got += s.len() as usize; }
                    if s.len() > 0 && rng.below(5) != 0 { c.segment_in(&seg(u32::MAX - 2999, base.wrapping_add(got as u32), ACK, &[]), t, &mut frames); }
                }
            }
            assert!(c.finished);
        }
    }

    #[test]
    fn a_guest_that_stops_answering_is_given_up_after_linuxs_retries() {
        let mut c = open();
        c.data(vec![0; 10], 0);
        let (mut t, mut sent) = (0, 0);
        let end = loop {
            t += 100_000;
            let mut out = Vec::new();
            if c.timers(t, &mut out) == Fate::TimedOut { break t; }
            sent += out.len();
        };
        // ip-sysctl.rst, tcp_retries2: 15 retries, 924.6 s for the smallest timeout
        assert_eq!(sent, 15);
        assert!((900_000_000..950_000_000).contains(&end), "{end}");
    }
}
