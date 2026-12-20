//! A station's own IP stack on a [`VirtualNet`], for chips that carry TCP/IP inside them and offer
//! it as sockets (a cellular modem driven by AT commands): name lookups through the network's
//! DNS, TCP connections and UDP datagrams, reported as [`Event`]s.
//!
//! The network is the station's own instance — the operator's network behind a modem — with its
//! DNS, the world's endpoints and, when the host's network is reachable, its NAT. The link to it
//! is a cable, not the air: frames arrive whole and in order, so this stack keeps no
//! retransmission timers. It does honour the peer's receive window, acknowledges every segment
//! at once, drops what arrives out of order (the relay sends it again) and announces an MSS of
//! 1460 and a 64 KiB window.

use std::collections::VecDeque;
use super::packet::{ethernet, ip_packet, transport_checksum, udp_packet};
use super::VirtualNet;

/// A socket's number in this stack.
pub type SocketId = u32;

const FIN: u8 = 0x01;
const SYN: u8 = 0x02;
const RST: u8 = 0x04;
const PSH: u8 = 0x08;
const ACK: u8 = 0x10;
const MSS: usize = 1460;
const WINDOW: u16 = 65_535;
/// The station's MAC on its network (locally administered; the network only answers it).
const MAC: [u8; 6] = [0x02, 0x4d, 0x35, 0x4d, 0x44, 0x4d];
/// A lookup the network never answers is given up after this long, as a resolver's timeout.
const DNS_TIMEOUT_US: u64 = 5_000_000;
/// A SYN the network never answers (the NAT's host connect is still pending) is given up after
/// this long.
const CONNECT_TIMEOUT_US: u64 = 30_000_000;

#[derive(Clone, Debug, PartialEq, Eq, emu_snap::Snap)]
pub enum Event {
    /// The answer to lookup `query`: the first A record, or none.
    Resolved { query: u32, addr: Option<[u8; 4]> },
    Connected(SocketId),
    /// The connection could not be made: refused (RST), or no answer in time.
    Refused(SocketId),
    Data(SocketId, Vec<u8>),
    /// A datagram on UDP socket `.0` from `.1`:`.2`.
    Datagram(SocketId, [u8; 4], u16, Vec<u8>),
    /// The peer closed its side (FIN) or reset an open connection.
    Closed(SocketId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
enum State { SynSent, Established, FinWait, Closed }

#[derive(emu_snap::Snap)]
struct Tcp {
    id: SocketId,
    port: u16,
    dst: [u8; 4],
    dport: u16,
    state: State,
    /// oldest unacknowledged and next sequence number
    snd_una: u32,
    snd_nxt: u32,
    rcv_nxt: u32,
    peer_window: u32,
    peer_mss: usize,
    /// bytes not sent yet
    out: VecDeque<u8>,
    /// a FIN goes once `out` is empty
    fin_queued: bool,
    peer_closed: bool,
    since_us: u64,
}

#[derive(emu_snap::Snap)]
struct Udp { id: SocketId, port: u16 }

#[derive(emu_snap::Snap)]
struct Lookup { query: u32, txid: u16, port: u16, since_us: u64 }

/// See the module's description.
#[derive(emu_snap::Snap)]
pub struct Stack {
    /// the network the station is on
    pub net: VirtualNet,
    tcp: Vec<Tcp>,
    udp: Vec<Udp>,
    lookups: Vec<Lookup>,
    events: VecDeque<Event>,
    next_id: SocketId,
    next_port: u16,
    next_query: u32,
    isn: u32,
    now_us: u64,
}

fn be16(b: &[u8]) -> u16 { u16::from_be_bytes([b[0], b[1]]) }
fn be32(b: &[u8]) -> u32 { u32::from_be_bytes([b[0], b[1], b[2], b[3]]) }
/// `a` is before `b` in sequence space.
fn before(a: u32, b: u32) -> bool { (a.wrapping_sub(b) as i32) < 0 }

impl Stack {
    pub fn new(net: VirtualNet) -> Self {
        Stack { net, tcp: Vec::new(), udp: Vec::new(), lookups: Vec::new(), events: VecDeque::new(), next_id: 1, next_port: 49_152,
                next_query: 1, isn: 0x4d35_0000, now_us: 0 }
    }
    /// The station's address on its network.
    pub fn address(&self) -> [u8; 4] { self.net.sta_ip }

    fn port(&mut self) -> u16 {
        let p = self.next_port;
        self.next_port = if p == u16::MAX { 49_152 } else { p + 1 };
        p
    }
    fn id(&mut self) -> SocketId { let id = self.next_id; self.next_id += 1; id }

    /// Hand an IPv4 packet to the network and take in what it answers at once.
    fn send_ip(&mut self, proto: u8, dst: &[u8; 4], payload: &[u8]) {
        let src = self.net.sta_ip;
        let frame = ethernet(&self.net.gw_mac, &MAC, 0x0800, &ip_packet(proto, &src, dst, payload));
        let replies = self.net.handle(&frame, self.now_us);
        for r in replies { self.frame_in(&r); }
    }

    // ------------------------------------------------------------------ DNS
    /// Look `name` up through the network's DNS server; the answer comes as `Event::Resolved`
    /// with the number returned. A dotted address answers at once.
    pub fn resolve(&mut self, name: &str, now_us: u64) -> u32 {
        self.now_us = now_us;
        let query = self.next_query; self.next_query += 1;
        if let Some(a) = parse_ipv4(name) { self.events.push_back(Event::Resolved { query, addr: Some(a) }); return query; }
        let txid = (query as u16) ^ 0x4d35;
        let mut q = Vec::with_capacity(18 + name.len());
        q.extend_from_slice(&txid.to_be_bytes());
        q.extend_from_slice(&[0x01, 0x00, 0, 1, 0, 0, 0, 0, 0, 0]);   // recursion desired, one question
        for label in name.trim_end_matches('.').split('.') {
            let l = label.as_bytes();
            if l.is_empty() || l.len() > 63 { self.events.push_back(Event::Resolved { query, addr: None }); return query; }
            q.push(l.len() as u8); q.extend_from_slice(l);
        }
        q.extend_from_slice(&[0, 0, 1, 0, 1]);                          // A, IN
        let port = self.port();
        self.lookups.push(Lookup { query, txid, port, since_us: now_us });
        let (src, dns) = (self.net.sta_ip, self.net.dns_ip);
        self.send_ip(17, &dns, &udp_packet(&src, &dns, port, 53, &q));
        query
    }

    fn dns_answer(&mut self, port: u16, d: &[u8]) {
        let Some(i) = self.lookups.iter().position(|l| l.port == port) else { return };
        if d.len() < 12 || be16(&d[0..2]) != self.lookups[i].txid { return; }
        let l = self.lookups.remove(i);
        let (qd, an) = (be16(&d[4..6]) as usize, be16(&d[6..8]) as usize);
        let mut p = 12;
        let skip_name = |d: &[u8], mut p: usize| -> Option<usize> {
            loop {
                let n = *d.get(p)? as usize;
                if n == 0 { return Some(p + 1); }
                if n & 0xc0 == 0xc0 { return Some(p + 2); }
                p += 1 + n;
            }
        };
        let mut addr = None;
        for _ in 0..qd { match skip_name(d, p) { Some(e) => p = e + 4, None => break } }
        for _ in 0..an {
            let Some(e) = skip_name(d, p) else { break };
            if e + 10 > d.len() { break; }
            let (kind, len) = (be16(&d[e..e + 2]), be16(&d[e + 8..e + 10]) as usize);
            if kind == 1 && len == 4 && e + 14 <= d.len() { addr = Some([d[e + 10], d[e + 11], d[e + 12], d[e + 13]]); break; }
            p = e + 10 + len;
        }
        self.events.push_back(Event::Resolved { query: l.query, addr });
    }

    // ------------------------------------------------------------------ UDP
    /// A UDP socket on a port of its own.
    pub fn udp_open(&mut self) -> SocketId {
        let (id, port) = (self.id(), self.port());
        self.udp.push(Udp { id, port });
        id
    }
    pub fn udp_send(&mut self, id: SocketId, dst: [u8; 4], dport: u16, data: &[u8], now_us: u64) -> bool {
        self.now_us = now_us;
        let Some(port) = self.udp.iter().find(|u| u.id == id).map(|u| u.port) else { return false };
        let src = self.net.sta_ip;
        self.send_ip(17, &dst, &udp_packet(&src, &dst, port, dport, data));
        true
    }

    // ------------------------------------------------------------------ TCP
    /// Open a TCP connection to `dst`:`dport`; `Event::Connected` or `Event::Refused` follows.
    pub fn connect(&mut self, dst: [u8; 4], dport: u16, now_us: u64) -> SocketId {
        self.now_us = now_us;
        let (id, port) = (self.id(), self.port());
        self.isn = self.isn.wrapping_add(0x0001_0000);
        let isn = self.isn;
        self.tcp.push(Tcp { id, port, dst, dport, state: State::SynSent, snd_una: isn, snd_nxt: isn.wrapping_add(1), rcv_nxt: 0,
                            peer_window: 0, peer_mss: 536, out: VecDeque::new(), fin_queued: false, peer_closed: false, since_us: now_us });
        let opts = [2, 4, (MSS >> 8) as u8, MSS as u8];
        self.segment_for(id, isn, SYN, &opts, &[]);
        id
    }
    /// Queue `data` on connection `id`; it goes as the peer's window allows.
    pub fn send(&mut self, id: SocketId, data: &[u8], now_us: u64) -> bool {
        self.now_us = now_us;
        let Some(c) = self.tcp.iter_mut().find(|c| c.id == id) else { return false };
        if c.fin_queued || !matches!(c.state, State::SynSent | State::Established) { return false; }
        c.out.extend(data);
        self.push(id);
        true
    }
    /// Bytes queued on `id` and not yet acknowledged by the peer.
    pub fn unacked(&self, id: SocketId) -> usize {
        self.tcp.iter().find(|c| c.id == id).map_or(0, |c| c.out.len() + c.snd_nxt.wrapping_sub(c.snd_una) as usize)
    }
    pub fn is_open(&self, id: SocketId) -> bool { self.tcp.iter().any(|c| c.id == id && c.state == State::Established) }
    /// Close socket `id` (TCP: a FIN after what is queued; UDP: at once). Nothing more is
    /// reported for it.
    pub fn close(&mut self, id: SocketId, now_us: u64) {
        self.now_us = now_us;
        self.udp.retain(|u| u.id != id);
        let Some(i) = self.tcp.iter().position(|c| c.id == id) else { return };
        match self.tcp[i].state {
            State::Established => { self.tcp[i].fin_queued = true; self.tcp[i].state = State::FinWait; self.push(id); }
            State::SynSent => {
                let c = self.tcp.remove(i);
                self.segment_raw(&c, c.snd_nxt, RST, &[], &[]);
            }
            _ => {}
        }
    }

    fn segment_raw(&mut self, c: &Tcp, seq: u32, flags: u8, opts: &[u8], data: &[u8]) {
        let hl = 20 + opts.len();
        let mut s = Vec::with_capacity(hl + data.len());
        s.extend_from_slice(&c.port.to_be_bytes()); s.extend_from_slice(&c.dport.to_be_bytes());
        s.extend_from_slice(&seq.to_be_bytes());
        s.extend_from_slice(&(if flags & SYN != 0 && flags & ACK == 0 { 0 } else { c.rcv_nxt }).to_be_bytes());
        s.push(((hl / 4) as u8) << 4); s.push(flags | if flags & SYN == 0 || flags & ACK != 0 { ACK } else { 0 });
        s.extend_from_slice(&WINDOW.to_be_bytes()); s.extend_from_slice(&[0, 0, 0, 0]);
        s.extend_from_slice(opts); s.extend_from_slice(data);
        let src = self.net.sta_ip;
        let check = transport_checksum(&src, &c.dst, 6, &s).to_be_bytes();
        s[16] = check[0]; s[17] = check[1];
        let dst = c.dst;
        self.send_ip(6, &dst, &s);
    }
    fn segment_for(&mut self, id: SocketId, seq: u32, flags: u8, opts: &[u8], data: &[u8]) {
        let Some(i) = self.tcp.iter().position(|c| c.id == id) else { return };
        // a snapshot of the header fields, so the reply can change the connection meanwhile
        let c = Tcp { id, port: self.tcp[i].port, dst: self.tcp[i].dst, dport: self.tcp[i].dport, state: self.tcp[i].state, snd_una: 0, snd_nxt: 0,
                      rcv_nxt: self.tcp[i].rcv_nxt, peer_window: 0, peer_mss: 0, out: VecDeque::new(), fin_queued: false, peer_closed: false, since_us: 0 };
        self.segment_raw(&c, seq, flags, opts, data);
    }

    /// Send what the peer's window takes, then the FIN once everything is out.
    fn push(&mut self, id: SocketId) {
        loop {
            let Some(c) = self.tcp.iter_mut().find(|c| c.id == id) else { return };
            if !matches!(c.state, State::Established | State::FinWait) { return; }
            let in_flight = c.snd_nxt.wrapping_sub(c.snd_una) as usize;
            let room = (c.peer_window as usize).saturating_sub(in_flight);
            let n = c.out.len().min(room).min(c.peer_mss);
            if n == 0 {
                if c.out.is_empty() && c.fin_queued {
                    c.fin_queued = false;
                    let seq = c.snd_nxt;
                    c.snd_nxt = c.snd_nxt.wrapping_add(1);
                    self.segment_for(id, seq, FIN | ACK, &[], &[]);
                }
                return;
            }
            let data: Vec<u8> = c.out.drain(..n).collect();
            let seq = c.snd_nxt;
            c.snd_nxt = c.snd_nxt.wrapping_add(n as u32);
            self.segment_for(id, seq, ACK | PSH, &[], &data);
        }
    }

    fn tcp_in(&mut self, src: [u8; 4], t: &[u8]) {
        if t.len() < 20 { return; }
        let off = ((t[12] >> 4) as usize) * 4;
        if off < 20 || off > t.len() { return; }
        let (sport, dport, seq, ack, flags) = (be16(&t[0..2]), be16(&t[2..4]), be32(&t[4..8]), be32(&t[8..12]), t[13]);
        let window = be16(&t[14..16]) as u32;
        let data = &t[off..];
        let Some(i) = self.tcp.iter().position(|c| c.port == dport && c.dport == sport && c.dst == src) else { return };
        let id = self.tcp[i].id;
        if flags & RST != 0 {
            let c = self.tcp.remove(i);
            match c.state {
                State::SynSent => self.events.push_back(Event::Refused(id)),
                State::Established if !c.peer_closed => self.events.push_back(Event::Closed(id)),
                _ => {}
            }
            return;
        }
        let c = &mut self.tcp[i];
        if c.state == State::SynSent {
            if flags & (SYN | ACK) != SYN | ACK || ack != c.snd_nxt { return; }
            c.state = State::Established;
            c.snd_una = ack;
            c.rcv_nxt = seq.wrapping_add(1);
            c.peer_window = window;
            c.peer_mss = mss_option(&t[20..off]).unwrap_or(536).min(MSS);
            let seq = c.snd_nxt;
            self.segment_for(id, seq, ACK, &[], &[]);
            self.events.push_back(Event::Connected(id));
            self.push(id);
            return;
        }
        if flags & ACK != 0 && !before(c.snd_nxt, ack) && before(c.snd_una, ack.wrapping_add(1)) {
            c.snd_una = ack;
            c.peer_window = window;
        }
        let mut reply = false;
        if !data.is_empty() || flags & FIN != 0 {
            reply = true;
            if seq == c.rcv_nxt && !c.peer_closed {
                c.rcv_nxt = c.rcv_nxt.wrapping_add(data.len() as u32);
                if !data.is_empty() { self.events.push_back(Event::Data(id, data.to_vec())); }
                if flags & FIN != 0 {
                    let c = &mut self.tcp[i];
                    c.rcv_nxt = c.rcv_nxt.wrapping_add(1);
                    c.peer_closed = true;
                    if c.state == State::Established { self.events.push_back(Event::Closed(id)); }
                }
            }
        }
        if reply { let seq = self.tcp[i].snd_nxt; self.segment_for(id, seq, ACK, &[], &[]); }
        self.push(id);
        // both sides closed and everything acknowledged: the connection is over
        let c = &self.tcp[i];
        if c.peer_closed && c.state == State::FinWait && !c.fin_queued && c.snd_una == c.snd_nxt { self.tcp.remove(i); }
    }

    fn frame_in(&mut self, f: &[u8]) {
        if f.len() < 34 || be16(&f[12..14]) != 0x0800 { return; }
        let p = &f[14..];
        let ihl = ((p[0] & 0xf) as usize) * 4;
        if p[0] >> 4 != 4 || ihl < 20 || p.len() < ihl { return; }
        let total = (be16(&p[2..4]) as usize).min(p.len());
        if total < ihl || p[16..20] != self.net.sta_ip { return; }
        let src = [p[12], p[13], p[14], p[15]];
        let body = &p[ihl..total];
        match p[9] {
            6 => self.tcp_in(src, body),
            17 if body.len() >= 8 => {
                let (sport, dport) = (be16(&body[0..2]), be16(&body[2..4]));
                let data = &body[8..(be16(&body[4..6]) as usize).clamp(8, body.len())];
                if sport == 53 && self.lookups.iter().any(|l| l.port == dport) { self.dns_answer(dport, data); return; }
                if let Some(u) = self.udp.iter().find(|u| u.port == dport) { self.events.push_back(Event::Datagram(u.id, src, sport, data.to_vec())); }
            }
            _ => {}
        }
    }

    /// Let the network run up to `now_us` and take what it sends; then the events since the
    /// last call.
    pub fn poll(&mut self, now_us: u64) -> Vec<Event> {
        self.now_us = now_us;
        for f in self.net.poll(now_us) { self.frame_in(&f); }
        for l in std::mem::take(&mut self.lookups) {
            if now_us.saturating_sub(l.since_us) >= DNS_TIMEOUT_US { self.events.push_back(Event::Resolved { query: l.query, addr: None }); }
            else { self.lookups.push(l); }
        }
        let late: Vec<SocketId> = self.tcp.iter().filter(|c| c.state == State::SynSent && now_us.saturating_sub(c.since_us) >= CONNECT_TIMEOUT_US).map(|c| c.id).collect();
        for id in late { self.close(id, now_us); self.events.push_back(Event::Refused(id)); }
        self.events.drain(..).collect()
    }
}

fn mss_option(o: &[u8]) -> Option<usize> {
    let mut i = 0;
    while i < o.len() {
        match o[i] {
            0 => return None,
            1 => i += 1,
            2 if i + 4 <= o.len() && o[i + 1] == 4 => return Some(be16(&o[i + 2..i + 4]) as usize),
            _ => { let l = *o.get(i + 1)? as usize; if l < 2 { return None; } i += l; }
        }
    }
    None
}

/// A dotted-quad IPv4 address.
pub fn parse_ipv4(s: &str) -> Option<[u8; 4]> {
    let mut a = [0u8; 4];
    let mut parts = s.split('.');
    for b in &mut a { *b = parts.next()?.parse().ok()?; }
    parts.next().is_none().then_some(a)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_until(s: &mut Stack, t: &mut u64, mut done: impl FnMut(&Event) -> bool) -> Vec<Event> {
        let mut all = Vec::new();
        for _ in 0..2000 {
            *t += 1000;
            let ev = s.poll(*t);
            let hit = ev.iter().any(&mut done);
            all.extend(ev);
            if hit { return all; }
        }
        panic!("no event after {} µs: {all:?}", t);
    }

    #[test]
    fn names_resolve_through_the_network_dns() {
        let mut s = Stack::new(VirtualNet::new(false));
        let q = s.resolve("api.example.com", 0);
        let ev = s.poll(1);
        assert_eq!(ev, vec![Event::Resolved { query: q, addr: Some([10, 0, 2, 3]) }], "the closed network's resolver answers its own address");
        let q = s.resolve("10.0.2.103", 2);
        assert_eq!(s.poll(3), vec![Event::Resolved { query: q, addr: Some([10, 0, 2, 103]) }]);
    }

    #[test]
    fn a_closed_network_refuses_connections() {
        let mut s = Stack::new(VirtualNet::new(false));
        let id = s.connect([10, 0, 2, 3], 443, 0);
        assert_eq!(s.poll(1), vec![Event::Refused(id)]);
        assert_eq!(s.net.tcp_rejects, 1);
    }

    #[test]
    fn http_to_the_world_endpoint_round_trips() {
        let mut s = Stack::new(VirtualNet::new(false));
        let mut t = 0;
        let id = s.connect([10, 0, 2, 103], 80, t);
        run_until(&mut s, &mut t, |e| *e == Event::Connected(id));
        assert!(s.send(id, b"GET /5000 HTTP/1.0\r\nHost: x\r\n\r\n", t));
        let ev = run_until(&mut s, &mut t, |e| *e == Event::Closed(id));
        let body: Vec<u8> = ev.iter().filter_map(|e| if let Event::Data(i, d) = e { (*i == id).then_some(d.clone()) } else { None }).flatten().collect();
        let text = String::from_utf8_lossy(&body);
        assert!(text.starts_with("HTTP/1.0 200"), "{text:.60}");
        let head = text.find("\r\n\r\n").unwrap() + 4;
        assert_eq!(body.len() - head, 5000);
        s.close(id, t);
        s.poll(t + 1000);
        assert!(s.tcp.is_empty(), "both sides closed: the connection is gone");
    }

    #[test]
    fn a_large_send_follows_the_window() {
        let mut s = Stack::new(VirtualNet::new(false));
        let mut t = 0;
        let id = s.connect([10, 0, 2, 101], 9, t);   // the sink takes everything
        run_until(&mut s, &mut t, |e| *e == Event::Connected(id));
        let data = vec![0x5a; 300_000];
        assert!(s.send(id, &data, t));
        for _ in 0..5000 { t += 1000; s.poll(t); if s.unacked(id) == 0 { break; } }
        assert_eq!(s.unacked(id), 0, "every byte was taken");
    }
}
