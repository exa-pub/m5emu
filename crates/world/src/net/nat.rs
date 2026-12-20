//! User-mode NAT: guest TCP and UDP flows are relayed through ordinary host sockets.
//!
//! TCP uses bounded buffers in both directions. SYN, data and FIN share one retransmission queue,
//! so a dropped virtual-air frame cannot discard acknowledged guest bytes or strand a handshake.
//! This is a small relay, without window scaling, SACK or congestion control, but it behaves like a
//! host's TCP where that limits throughput: it advertises a 64 KiB window and an MSS of 1460, fills
//! whatever window the guest advertises in segments of the guest's MSS, retransmits on three
//! duplicate ACKs (RFC 5681 3.2) as well as on its timer, and probes a zero window the way Linux
//! does (`tcp_send_probe0`: an ACK one byte behind, on a backed-off persist timer) instead of
//! pushing a byte into it.
//!
//! Every result of the host's sockets passes through the [`Boundary`], which can record it or
//! play a recording back instead (`--record`, `--replay`). The sockets are read only in `poll`,
//! at the network's fixed emulated period.

use std::collections::VecDeque;
use std::io::{self, ErrorKind, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use crate::net::boundary::{Boundary, HostTcp, HostUdp};
use crate::net::packet::{ethernet, ip_packet, transport_checksum, udp_packet, GATEWAY_MAC};

/// The largest segment the relay sends, and the MSS it announces: an Ethernet path's 1460.
const MSS: usize = 1460;
/// The MSS of a guest that announces none (RFC 9293 3.7.1).
const DEFAULT_MSS: usize = 536;
/// The receive window the relay advertises: the largest without window scaling.
const WINDOW: u16 = 65_535;
const RETRANSMIT_US: u64 = 300_000;
/// The first zero-window probe, then doubling up to 64 times it: Linux's TCP_RTO_MIN (200 ms) and
/// TCP_RTO_MAX backoff of the persist timer.
const PERSIST_US: u64 = 200_000;
/// Duplicate ACKs that trigger a fast retransmit (RFC 5681).
const DUP_ACKS: u8 = 3;
const IDLE_CLOSE_US: u64 = 120_000_000;
const TIME_WAIT_US: u64 = 30_000_000;
const MAX_FLOWS: usize = 64;
const MAX_CONNECTS: usize = 8;
const UDP_BATCH: usize = 16;
const FIN: u8 = 0x01;
const SYN: u8 = 0x02;
const RST: u8 = 0x04;
const ACK: u8 = 0x10;
const PSH: u8 = 0x08;

/// The MSS option of a SYN's options, or the default when it has none.
fn guest_mss(options: &[u8]) -> usize {
    let mut i = 0;
    while i < options.len() {
        match options[i] {
            0 => break,
            1 => i += 1,
            2 if i + 4 <= options.len() && options[i + 1] == 4 => return u16::from_be_bytes([options[i + 2], options[i + 3]]).max(64) as usize,
            _ => { let l = *options.get(i + 1).unwrap_or(&0) as usize; if l < 2 { break; } i += l; }
        }
    }
    DEFAULT_MSS
}

fn ip(a: &[u8; 4]) -> Ipv4Addr { Ipv4Addr::from(*a) }
fn address(a: &[u8; 4], port: u16) -> SocketAddr { SocketAddr::new(IpAddr::V4(ip(a)), port) }

// A permit belongs to the blocking connect worker, not its guest flow. Removing a flow with RST
// must not free a slot while connect_timeout is still running on the host.
static CONNECTING: AtomicUsize = AtomicUsize::new(0);
struct ConnectPermit<'a>(&'a AtomicUsize);
impl<'a> ConnectPermit<'a> {
    fn acquire(counter: &'a AtomicUsize) -> Option<Self> {
        counter.try_update(Ordering::Relaxed, Ordering::Relaxed, |n| (n < MAX_CONNECTS).then_some(n + 1)).ok().map(|_| Self(counter))
    }
}
impl Drop for ConnectPermit<'_> {
    fn drop(&mut self) { self.0.fetch_sub(1, Ordering::Relaxed); }
}

fn connect(addr: SocketAddr) -> Option<Receiver<io::Result<TcpStream>>> {
    let permit = ConnectPermit::acquire(&CONNECTING)?;
    let (tx, rx) = channel();
    std::thread::Builder::new().name("nat-connect".into()).spawn(move || {
        let _permit = permit;
        let result = TcpStream::connect_timeout(&addr, std::time::Duration::from_secs(4))
            .and_then(|sock| { sock.set_nonblocking(true)?; sock.set_nodelay(true)?; Ok(sock) });
        let _ = tx.send(result);
    }).ok()?;
    Some(rx)
}

/// A flow's host side: the connect worker's answer (None in replay), the socket (None in replay).
enum Transport { Connecting(Option<Receiver<io::Result<TcpStream>>>), Connected(HostTcp), TimeWait, Closed }
/// A flow of the world's own endpoints holds no host socket and is saved; a flow to the host's
/// network cannot be (docs/snapshots.md).
impl emu_snap::Snap for Transport {
    fn snap(&mut self, s: &mut emu_snap::Snapper) {
        let current = match self { Transport::Connecting(None) => 0u8, Transport::Connected(None) => 1, Transport::TimeWait => 2, Transport::Closed => 3,
                                   Transport::Connecting(Some(_)) | Transport::Connected(Some(_)) => { s.fail(HOST_FLOWS); return; } };
        let mut v = current;
        v.snap(s);
        *self = match v { 0 => Transport::Connecting(None), 1 => Transport::Connected(None), 2 => Transport::TimeWait, 3 => Transport::Closed, _ => { s.fail("bad TCP transport"); return; } };
    }
    /// A flow the snapshot has and the loading machine does not yet (its state is loaded over it).
    fn fresh() -> Option<Self> { Some(Transport::Closed) }
}
const HOST_FLOWS: &str = "a connection to the host's network cannot be saved in a snapshot: run with --no-internet";
fn snap_host_udp(sock: &mut HostUdp, s: &mut emu_snap::Snapper) { if sock.is_some() { s.fail(HOST_FLOWS); } }
#[derive(Clone, Copy, PartialEq, Eq, emu_snap::Snap)]
enum GuestWrite { Open, Draining, Closed }

#[derive(emu_snap::Snap)]
struct Sent {
    seq: u32,
    flags: u8,
    data: Vec<u8>,
    at_us: u64,
}
impl Sent {
    fn len(&self) -> usize { self.data.len() + usize::from(self.flags & (SYN | FIN) != 0) }
}

#[derive(emu_snap::Snap)]
struct Tcp {
    /// the flow's number in the boundary's recording
    id: u64,
    guest_mac: [u8; 6], guest_ip: [u8; 4], guest_port: u16, dst_ip: [u8; 4], dst_port: u16,
    transport: Transport,
    guest_write: GuestWrite,
    host_closed: bool,
    our_seq: u32,
    guest_seq: u32,
    guest_window: u16,
    /// the guest's MSS: the most the relay puts in one segment
    mss: usize,
    to_host: VecDeque<u8>,
    unacked: VecDeque<Sent>,
    last_activity_us: u64,
    /// duplicate ACKs in a row, and the zero-window persist timer with its backoff
    dup_acks: u8,
    persist_at_us: Option<u64>,
    persist_backoff: u32,
}

impl Tcp {
    fn handshake_pending(&self) -> bool { self.unacked.front().is_some_and(|s| s.flags & SYN != 0) }
    fn in_flight(&self) -> usize { self.unacked.iter().map(Sent::len).sum() }

    fn acknowledge(&mut self, ack: u32) {
        let Some(first) = self.unacked.front() else { return };
        let mut count = ack.wrapping_sub(first.seq) as usize;
        if count > self.in_flight() { return; } // old or beyond anything sent
        while count > 0 {
            let sent = self.unacked.front_mut().unwrap();
            let n = sent.len();
            if count < n {
                sent.data.drain(..count);
                sent.seq = ack;
                break;
            }
            count -= n;
            self.unacked.pop_front();
        }
    }

    fn accept(&mut self, seq: u32, data: &[u8], fin: bool) {
        if self.guest_write != GuestWrite::Open || seq != self.guest_seq { return; }
        if data.len() > WINDOW as usize - self.to_host.len() { return; }
        self.to_host.extend(data);
        self.guest_seq = self.guest_seq.wrapping_add(data.len() as u32);
        if fin {
            self.guest_seq = self.guest_seq.wrapping_add(1);
            self.guest_write = GuestWrite::Draining;
        }
    }

    fn segment(&self, flags: u8, data: &[u8], seq: u32) -> Vec<u8> {
        let mut seg = Vec::with_capacity(24 + data.len());
        seg.extend_from_slice(&self.dst_port.to_be_bytes());
        seg.extend_from_slice(&self.guest_port.to_be_bytes());
        seg.extend_from_slice(&seq.to_be_bytes());
        seg.extend_from_slice(&self.guest_seq.to_be_bytes());
        // a SYN carries the MSS option
        let syn = flags & SYN != 0;
        seg.extend_from_slice(&[if syn { 0x60 } else { 0x50 }, flags]);
        seg.extend_from_slice(&(WINDOW - self.to_host.len() as u16).to_be_bytes());
        seg.extend_from_slice(&[0; 4]);
        if syn { seg.extend_from_slice(&[2, 4]); seg.extend_from_slice(&(MSS as u16).to_be_bytes()); }
        seg.extend_from_slice(data);
        let check = transport_checksum(&self.dst_ip, &self.guest_ip, 6, &seg);
        seg[16..18].copy_from_slice(&check.to_be_bytes());
        ethernet(&self.guest_mac, &GATEWAY_MAC, 0x0800, &ip_packet(6, &self.dst_ip, &self.guest_ip, &seg))
    }

    fn send(&mut self, flags: u8, data: Vec<u8>, now_us: u64) -> Vec<u8> {
        let frame = self.segment(flags, &data, self.our_seq);
        let sent = Sent { seq: self.our_seq, flags, data, at_us: now_us };
        self.our_seq = self.our_seq.wrapping_add(sent.len() as u32);
        self.unacked.push_back(sent);
        frame
    }

    fn retransmit(&mut self, now_us: u64) -> Option<Vec<u8>> {
        let sent = self.unacked.front_mut()?;
        if now_us.wrapping_sub(sent.at_us) < RETRANSMIT_US { return None; }
        Some(self.resend_first(now_us))
    }
    /// The oldest unacknowledged segment again, its timer restarted.
    fn resend_first(&mut self, now_us: u64) -> Vec<u8> {
        let sent = self.unacked.front_mut().expect("a segment in flight");
        sent.at_us = now_us;
        let sent = self.unacked.front().unwrap();
        self.segment(sent.flags, &sent.data, sent.seq)
    }
    /// At a zero window with nothing in flight, an ACK one byte behind makes the guest repeat its
    /// window; the timer backs off while the window stays shut.
    fn persist(&mut self, now_us: u64) -> Option<Vec<u8>> {
        if self.guest_window != 0 || !self.unacked.is_empty() || self.host_closed { self.persist_at_us = None; self.persist_backoff = 0; return None; }
        let at = *self.persist_at_us.get_or_insert(now_us + PERSIST_US);
        if now_us < at { return None; }
        self.persist_backoff = (self.persist_backoff + 1).min(6);
        self.persist_at_us = Some(now_us + (PERSIST_US << self.persist_backoff));
        Some(self.segment(ACK, &[], self.our_seq.wrapping_sub(1)))
    }

    fn closed(&self) -> bool {
        matches!(self.transport, Transport::Closed)
    }
}

/// Preserve every unwritten byte across short writes and WouldBlock. Returns bytes actually sent.
fn flush_pending(writer: &mut impl Write, pending: &mut VecDeque<u8>) -> io::Result<usize> {
    let mut written = 0;
    while !pending.is_empty() {
        match writer.write(pending.as_slices().0) {
            Ok(0) => return Err(ErrorKind::WriteZero.into()),
            Ok(n) => { pending.drain(..n); written += n; }
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e) if e.kind() == ErrorKind::WouldBlock => break,
            Err(e) => return Err(e),
        }
    }
    Ok(written)
}

#[derive(emu_snap::Snap)]
struct Udp {
    id: u64,
    guest_mac: [u8; 6], guest_ip: [u8; 4], guest_port: u16, dst_ip: [u8; 4], dst_port: u16,
    reply_src: [u8; 4], // DNS's guest-visible address, before host resolver redirection
    #[snap(with = "snap_host_udp")]
    sock: HostUdp,
    last_activity_us: u64,
}

#[derive(emu_snap::Snap)]
pub struct Nat {
    tcp: Vec<Tcp>,
    udp: Vec<Udp>,
    isn: u32,
    /// the number the next flow gets
    next_flow: u64,
    boundary: Boundary,
    pub resolver: [u8; 4],
    pub log: bool,
    pub tcp_opened: u64, pub tcp_refused: u64, pub udp_flows: u64,
    pub udp_evicted: u64, pub udp_send_errors: u64,
    pub bytes_to_host: u64, pub bytes_to_guest: u64,
}

impl Nat {
    /// A NAT to the host's network, live.
    pub fn new(log: bool) -> Self { Self::with_boundary(log, Boundary::live()) }
    pub fn portal_passed(&self) -> bool { self.boundary.portal_passed() }
    pub fn reopen_portal(&mut self) { self.boundary.reopen_portal() }
    /// The world's virtual endpoints (`endpoint`), with this relay's TCP in front of them.
    pub fn endpoints(log: bool) -> Self { Self::with_boundary(log, Boundary::virtual_endpoints()) }
    /// A NAT whose host side is `boundary`: live, recording or replaying. The resolver is the one
    /// the recording names, else the host's.
    pub fn with_boundary(log: bool, boundary: Boundary) -> Self {
        let resolver = boundary.header().map_or_else(host_resolver, |h| h.resolver);
        Self { tcp: Vec::new(), udp: Vec::new(), isn: 0x1000, next_flow: 1, boundary, resolver, log,
            tcp_opened: 0, tcp_refused: 0, udp_flows: 0, udp_evicted: 0, udp_send_errors: 0, bytes_to_host: 0, bytes_to_guest: 0 }
    }

    /// Forward a UDP datagram through a connected socket, which accepts replies only from its peer.
    #[allow(clippy::too_many_arguments, reason = "packet fields stay explicit at the protocol boundary")]
    pub fn udp_out(&mut self, gmac: &[u8; 6], gip: &[u8; 4], sport: u16, dip: &[u8; 4], reply_src: &[u8; 4],
                   dport: u16, payload: &[u8], now_us: u64) {
        let idx = self.udp.iter().position(|f| f.guest_ip == *gip && f.guest_port == sport && f.dst_ip == *dip && f.dst_port == dport);
        let idx = match idx {
            Some(i) => i,
            None => {
                let id = self.next_flow; self.next_flow += 1;
                let open = || {
                    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
                    (sock.connect(address(dip, dport)).is_ok() && sock.set_nonblocking(true).is_ok()).then_some(sock)
                };
                let Some(sock) = self.boundary.udp_open(id, now_us, dip, open) else { return };
                if self.udp.len() >= MAX_FLOWS {
                    let oldest = self.udp.iter().enumerate().max_by_key(|(_, f)| now_us.wrapping_sub(f.last_activity_us)).unwrap().0;
                    self.udp.remove(oldest);
                    self.udp_evicted += 1;
                    if self.log { eprintln!("[nat] UDP evicted least recently active flow (table full)"); }
                }
                self.udp.push(Udp { id, guest_mac: *gmac, guest_ip: *gip, guest_port: sport, dst_ip: *dip, dst_port: dport,
                    reply_src: *reply_src, sock, last_activity_us: now_us });
                self.udp_flows += 1;
                if self.log { eprintln!("[nat] UDP {}:{} -> {}:{} ({} bytes)", ip(gip), sport, ip(dip), dport, payload.len()); }
                self.udp.len() - 1
            }
        };
        let flow = &mut self.udp[idx];
        flow.last_activity_us = now_us;
        match self.boundary.udp_send(flow.id, now_us, &flow.sock, payload) {
            Ok(n) => self.bytes_to_host += n as u64,
            Err(e) => {
                self.udp_send_errors += 1;
                if self.log { eprintln!("[nat] UDP {}:{} send failed: {}", ip(dip), dport, e); }
            }
        }
    }

    pub fn tcp_in(&mut self, gmac: &[u8; 6], gip: &[u8; 4], dip: &[u8; 4], seg: &[u8], now_us: u64) -> Vec<Vec<u8>> {
        self.tcp_in_with_connect(gmac, gip, dip, seg, now_us, connect)
    }

    #[allow(clippy::too_many_arguments, reason = "inject the connector without process-global state in admission tests")]
    fn tcp_in_with_connect(&mut self, gmac: &[u8; 6], gip: &[u8; 4], dip: &[u8; 4], seg: &[u8], now_us: u64,
                           connector: impl FnOnce(SocketAddr) -> Option<Receiver<io::Result<TcpStream>>>) -> Vec<Vec<u8>> {
        if seg.len() < 20 { return Vec::new(); }
        let off = ((seg[12] >> 4) as usize) * 4;
        if off < 20 || off > seg.len() { return Vec::new(); }
        let sport = u16::from_be_bytes([seg[0], seg[1]]);
        let dport = u16::from_be_bytes([seg[2], seg[3]]);
        let seq = u32::from_be_bytes(seg[4..8].try_into().unwrap());
        let ack = u32::from_be_bytes(seg[8..12].try_into().unwrap());
        let flags = seg[13];
        let data = &seg[off..];
        let window = u16::from_be_bytes([seg[14], seg[15]]);
        let idx = self.tcp.iter().position(|c| c.guest_ip == *gip && c.guest_port == sport && c.dst_port == dport && c.dst_ip == *dip);
        if flags & (SYN | ACK | RST) == SYN && idx.is_none() {
            let evict = if self.tcp.len() >= MAX_FLOWS {
                // Finished flows remember final ACKs only while their bounded slots are spare.
                let Some(i) = self.tcp.iter().position(|c| matches!(c.transport, Transport::TimeWait | Transport::Closed)) else { return Vec::new() };
                Some(i)
            } else { None };
            let id = self.next_flow; self.next_flow += 1;
            let Some(pending) = self.boundary.tcp_connect(id, now_us, dip, || connector(address(dip, dport))) else { return Vec::new() };
            if let Some(i) = evict { self.tcp.remove(i); }
            self.isn = self.isn.wrapping_add(0x10000);
            self.tcp.push(Tcp { id, guest_mac: *gmac, guest_ip: *gip, guest_port: sport, dst_ip: *dip, dst_port: dport,
                transport: Transport::Connecting(pending), guest_write: GuestWrite::Open, host_closed: false,
                our_seq: self.isn, guest_seq: seq.wrapping_add(1), guest_window: window, mss: guest_mss(&seg[20..off]).min(MSS),
                to_host: VecDeque::new(), unacked: VecDeque::new(), last_activity_us: now_us, dup_acks: 0, persist_at_us: None, persist_backoff: 0 });
            if self.log { eprintln!("[nat] TCP {}:{} -> {}:{} connecting", ip(gip), sport, ip(dip), dport); }
            return Vec::new();
        }
        let Some(i) = idx else { return Vec::new() };
        let c = &mut self.tcp[i];
        c.last_activity_us = now_us;
        if flags & RST != 0 { c.transport = Transport::Closed; return Vec::new(); }
        if matches!(c.transport, Transport::TimeWait) {
            return if flags & FIN != 0 { vec![c.segment(ACK, &[], c.our_seq)] } else { Vec::new() };
        }
        if flags & SYN != 0 {
            return if c.handshake_pending() { vec![c.segment(SYN | ACK, &[], c.unacked[0].seq)] } else { Vec::new() };
        }
        if !matches!(c.transport, Transport::Connected(_)) { return Vec::new(); }
        let mut out = Vec::new();
        if flags & ACK != 0 {
            let duplicate = data.is_empty() && flags & FIN == 0 && window == c.guest_window && c.unacked.front().is_some_and(|s| s.seq == ack);
            c.acknowledge(ack); c.guest_window = window;
            if duplicate {
                c.dup_acks = c.dup_acks.saturating_add(1);
                if c.dup_acks == DUP_ACKS { out.push(c.resend_first(now_us)); }
            } else { c.dup_acks = 0; }
        }
        if c.handshake_pending() { return out; }
        if !data.is_empty() || flags & FIN != 0 {
            c.accept(seq, data, flags & FIN != 0);
            out.push(c.segment(ACK, &[], c.our_seq));
        }
        out
    }

    /// Pump a bounded amount of host traffic, then retransmit and expire flows.
    pub fn poll(&mut self, now_us: u64) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        for c in &mut self.tcp {
            if c.closed() { continue; }
            if c.host_closed && c.guest_write == GuestWrite::Closed && c.unacked.is_empty()
                && matches!(c.transport, Transport::Connected(_)) {
                // Release the host socket but keep enough state to re-ACK a lost final ACK.
                c.transport = Transport::TimeWait;
                c.last_activity_us = now_us;
            }
            if let Transport::Connecting(rx) = &c.transport {
                let worker = || match rx.as_ref()?.try_recv() {
                    Ok(result) => Some(result),
                    Err(TryRecvError::Disconnected) => Some(Err(ErrorKind::ConnectionAborted.into())),
                    Err(TryRecvError::Empty) => None,
                };
                match self.boundary.tcp_ready(c.id, now_us, worker) {
                    Some(Ok(sock)) => {
                        c.transport = Transport::Connected(sock);
                        self.tcp_opened += 1;
                        if self.log { eprintln!("[nat] TCP {}:{} connected", ip(&c.dst_ip), c.dst_port); }
                        out.push(c.send(SYN | ACK, Vec::new(), now_us));
                    }
                    Some(Err(e)) => {
                        if self.log { eprintln!("[nat] TCP {}:{} failed: {}", ip(&c.dst_ip), c.dst_port, e); }
                        self.tcp_refused += 1;
                        out.push(c.segment(RST | ACK, &[], c.our_seq));
                        c.transport = Transport::Closed;
                    }
                    None => {}
                }
            }
            if matches!(c.transport, Transport::Connected(_)) && !c.handshake_pending() {
                let Transport::Connected(sock) = &mut c.transport else { unreachable!() };
                let queued = c.to_host.len();
                match flush_pending(&mut self.boundary.tcp(c.id, now_us, sock), &mut c.to_host) {
                    Ok(n) => self.bytes_to_host += n as u64,
                    Err(_) => { out.push(c.segment(RST | ACK, &[], c.our_seq)); c.transport = Transport::Closed; continue; }
                }
                if c.guest_write == GuestWrite::Draining && c.to_host.is_empty() {
                    self.boundary.tcp(c.id, now_us, sock).shutdown_write();
                    c.guest_write = GuestWrite::Closed;
                }
                if c.to_host.len() < queued { out.push(c.segment(ACK, &[], c.our_seq)); } // reopen the receive window
                // fill the guest's window; a shut one is probed by `persist`
                let send_window = usize::from(c.guest_window);
                while !c.host_closed && c.in_flight() < send_window {
                    let room = send_window - c.in_flight();
                    let mut buf = [0; MSS];
                    let Transport::Connected(sock) = &mut c.transport else { break };
                    match self.boundary.tcp(c.id, now_us, sock).read(&mut buf[..room.min(c.mss)]) {
                        Ok(0) => { c.host_closed = true; out.push(c.send(FIN | ACK, Vec::new(), now_us)); }
                        Ok(n) => {
                            if self.log { eprintln!("[nat] TCP {}:{} -> guest {} bytes (seq {})", ip(&c.dst_ip), c.dst_port, n, c.our_seq); }
                            self.bytes_to_guest += n as u64;
                            c.last_activity_us = now_us;
                            out.push(c.send(PSH | ACK, buf[..n].to_vec(), now_us));
                        }
                        Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                        Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                        Err(_) => { out.push(c.segment(RST | ACK, &[], c.our_seq)); c.transport = Transport::Closed; break; }
                    }
                }
            }
            if let Some(frame) = c.retransmit(now_us) { out.push(frame); }
            if matches!(c.transport, Transport::Connected(_)) && !c.handshake_pending() { if let Some(frame) = c.persist(now_us) { out.push(frame); } }
        }
        for flow in &mut self.udp {
            let mut buf = [0; 2048];
            for _ in 0..UDP_BATCH {
                let Ok(n) = self.boundary.udp_recv(flow.id, now_us, &flow.sock, &mut buf) else { break };
                if self.log { eprintln!("[nat] UDP reply {} bytes -> guest port {}", n, flow.guest_port); }
                self.bytes_to_guest += n as u64;
                flow.last_activity_us = now_us;
                let udp = udp_packet(&flow.reply_src, &flow.guest_ip, flow.dst_port, flow.guest_port, &buf[..n]);
                out.push(ethernet(&flow.guest_mac, &GATEWAY_MAC, 0x0800, &ip_packet(17, &flow.reply_src, &flow.guest_ip, &udp)));
            }
        }
        self.tcp.retain(|c| {
            let timeout = if matches!(c.transport, Transport::TimeWait) { TIME_WAIT_US } else { IDLE_CLOSE_US };
            !c.closed() && now_us.wrapping_sub(c.last_activity_us) < timeout
        });
        self.udp.retain(|f| now_us.wrapping_sub(f.last_activity_us) < IDLE_CLOSE_US);
        self.boundary.flush();
        out
    }
}

/// The host's DNS resolver: the first IPv4 `nameserver` of /etc/resolv.conf, else 1.1.1.1.
pub fn host_resolver() -> [u8; 4] {
    if let Ok(conf) = std::fs::read_to_string("/etc/resolv.conf") {
        for line in conf.lines() {
            if let Some(rest) = line.trim().strip_prefix("nameserver ") {
                if let Ok(a) = rest.trim().parse::<Ipv4Addr>() { return a.octets(); }
            }
        }
    }
    [1, 1, 1, 1]
}

#[cfg(test)]
mod tests;
