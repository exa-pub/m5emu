//! User-mode NAT: guest TCP and UDP flows are relayed through ordinary host sockets.
//!
//! The guest's TCP ends here, at a [`Conn`] that behaves as the far host's TCP would (`tcp`), and
//! its bytes go through a host socket with bounded buffers in both directions. What a guest does
//! cannot take more than [`MAX_FLOWS`] sockets of each kind, nor wedge the relay: with the table
//! full the flow quiet for longest makes room.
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
use crate::net::packet::{ethernet, ip_packets, udp_packet, GATEWAY_MAC};
use crate::net::tcp::{Conn, Ends, Fate, Segment, ACK, MSS, RST, SYN};

/// A quiet TCP connection is forgotten after 2 h 4 min, one that is opening or half closed after
/// 4 min (RFC 5382 REQ-5), a UDP flow after 2 min (RFC 4787 REQ-5: not sooner).
const TCP_IDLE_US: u64 = 7_440_000_000;
const TCP_TRANSITORY_US: u64 = 240_000_000;
const UDP_IDLE_US: u64 = 120_000_000;
/// Linux's TIME-WAIT (`TCP_TIMEWAIT_LEN`).
const TIME_WAIT_US: u64 = 60_000_000;
const MAX_FLOWS: usize = 64;
const MAX_CONNECTS: usize = 8;
const UDP_BATCH: usize = 16;
/// The largest UDP payload over IPv4.
const UDP_MAX: usize = 65_507;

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

#[derive(emu_snap::Snap)]
struct Tcp {
    /// the flow's number in the boundary's recording
    id: u64,
    conn: Conn,
    transport: Transport,
    /// the guest's FIN went on to the host
    host_shut: bool,
    last_activity_us: u64,
}

impl Tcp {
    fn closed(&self) -> bool { matches!(self.transport, Transport::Closed) }
    fn idle_limit_us(&self) -> u64 {
        match self.transport {
            Transport::TimeWait => TIME_WAIT_US,
            Transport::Connected(_) if !self.conn.handshake_pending() && !self.conn.guest_done && !self.conn.finished => TCP_IDLE_US,
            _ => TCP_TRANSITORY_US,
        }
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
    /// the identification of the next fragmented datagram
    ip_id: u16,
    #[snap(skip)]
    udp_buffer: Vec<u8>,
    /// the number the next flow gets
    next_flow: u64,
    boundary: Boundary,
    pub resolver: [u8; 4],
    pub log: bool,
    pub tcp_opened: u64, pub tcp_refused: u64, pub udp_flows: u64,
    pub udp_evicted: u64, pub tcp_evicted: u64, pub udp_send_errors: u64,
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
        Self { tcp: Vec::new(), udp: Vec::new(), isn: 0x1000, ip_id: 0, udp_buffer: Vec::new(), next_flow: 1, boundary, resolver, log,
            tcp_opened: 0, tcp_refused: 0, udp_flows: 0, udp_evicted: 0, tcp_evicted: 0, udp_send_errors: 0, bytes_to_host: 0, bytes_to_guest: 0 }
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
                    let gone = self.udp.remove(oldest);
                    self.boundary.forget(gone.id);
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
        let Some(s) = Segment::parse(seg) else { return Vec::new() };
        let ends = Ends { guest_mac: *gmac, guest_ip: *gip, guest_port: s.sport, dst_ip: *dip, dst_port: s.dport };
        let opens = s.flags & (SYN | ACK | RST) == SYN;
        let mut idx = self.tcp.iter().position(|c| !c.closed() && c.conn.ends == Ends { guest_mac: c.conn.ends.guest_mac, ..ends });
        if let Some(i) = idx.filter(|_| opens) {
            // a guest that uses its port again: after a connection it closed first at once, else with
            // a sequence number past the old one's (RFC 9293 3.6.1); while the host still connects,
            // another SYN is another connection
            let c = &self.tcp[i];
            let again = match c.transport {
                Transport::TimeWait => !c.conn.active_close || c.conn.accepts_syn_after(&s),
                Transport::Connecting(_) => !c.conn.same_syn(&s),
                _ => false,
            };
            if again { let gone = self.tcp.remove(i); self.boundary.forget(gone.id); idx = None; }
        }
        let Some(i) = idx else {
            if !opens { return ends.refuse(&s).into_iter().collect(); }
            self.open(ends, &s, now_us, connector);
            return Vec::new();
        };
        let c = &mut self.tcp[i];
        c.last_activity_us = now_us;
        let mut out = Vec::new();
        match c.transport {
            // nothing was answered yet; a reset gives the attempt up
            Transport::Connecting(_) => if s.flags & RST != 0 { c.transport = Transport::Closed; },
            Transport::TimeWait => if s.flags & RST != 0 { c.transport = Transport::Closed; } else { out.push(c.conn.ack()); },
            Transport::Connected(_) => if c.conn.segment_in(&s, now_us, &mut out) == Fate::Reset { c.transport = Transport::Closed; },
            Transport::Closed => {}
        }
        out
    }

    /// A SYN of a new flow: the host starts to connect, and the SYN-ACK follows once it has. With
    /// no connect to spare nothing answers, and the guest's SYN comes again.
    fn open(&mut self, ends: Ends, syn: &Segment, now_us: u64, connector: impl FnOnce(SocketAddr) -> Option<Receiver<io::Result<TcpStream>>>) {
        let id = self.next_flow; self.next_flow += 1;
        let Some(pending) = self.boundary.tcp_connect(id, now_us, &ends.dst_ip, || connector(address(&ends.dst_ip, ends.dst_port))) else { return };
        if self.tcp.len() >= MAX_FLOWS {
            // what is over goes first, then the connection that was quiet for longest
            let i = self.tcp.iter().position(|c| matches!(c.transport, Transport::TimeWait | Transport::Closed)).unwrap_or_else(|| {
                self.tcp_evicted += 1;
                self.tcp.iter().enumerate().min_by_key(|(_, c)| c.last_activity_us).unwrap().0
            });
            let gone = self.tcp.remove(i);
            self.boundary.forget(gone.id);
        }
        self.isn = self.isn.wrapping_add(0x10000);
        self.tcp.push(Tcp { id, conn: Conn::new(ends, self.isn, syn), transport: Transport::Connecting(pending), host_shut: false, last_activity_us: now_us });
        if self.log { eprintln!("[nat] TCP {}:{} -> {}:{} connecting", ip(&ends.guest_ip), ends.guest_port, ip(&ends.dst_ip), ends.dst_port); }
    }

    /// Pump a bounded amount of host traffic, then retransmit and expire flows.
    pub fn poll(&mut self, now_us: u64) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        for c in &mut self.tcp {
            if c.closed() { continue; }
            let Ends { dst_ip, dst_port, .. } = c.conn.ends;
            if c.conn.finished && c.host_shut && c.conn.all_acked() && matches!(c.transport, Transport::Connected(_)) {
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
                        if self.log { eprintln!("[nat] TCP {}:{dst_port} connected", ip(&dst_ip)); }
                        out.push(c.conn.syn_ack(now_us));
                    }
                    Some(Err(e)) => {
                        if self.log { eprintln!("[nat] TCP {}:{dst_port} failed: {}", ip(&dst_ip), e); }
                        self.tcp_refused += 1;
                        out.push(c.conn.reset());
                        c.transport = Transport::Closed;
                    }
                    None => {}
                }
            }
            if matches!(c.transport, Transport::Connected(_)) && !c.conn.handshake_pending() {
                let Transport::Connected(sock) = &mut c.transport else { unreachable!() };
                let queued = c.conn.received.len();
                match flush_pending(&mut self.boundary.tcp(c.id, now_us, sock), &mut c.conn.received) {
                    Ok(n) => self.bytes_to_host += n as u64,
                    Err(_) => { out.push(c.conn.reset()); c.transport = Transport::Closed; continue; }
                }
                if c.conn.guest_done && !c.host_shut && c.conn.received.is_empty() {
                    self.boundary.tcp(c.id, now_us, sock).shutdown_write();
                    c.host_shut = true;
                }
                if c.conn.received.len() < queued { out.extend(c.conn.window_update()); }
                loop {
                    let room = c.conn.room();
                    if room == 0 { break; }
                    let mut buf = [0; MSS];
                    let Transport::Connected(sock) = &mut c.transport else { break };
                    match self.boundary.tcp(c.id, now_us, sock).read(&mut buf[..room]) {
                        Ok(0) => out.push(c.conn.finish(now_us)),
                        Ok(n) => {
                            if self.log { eprintln!("[nat] TCP {}:{dst_port} -> guest {n} bytes", ip(&dst_ip)); }
                            self.bytes_to_guest += n as u64;
                            c.last_activity_us = now_us;
                            out.push(c.conn.data(buf[..n].to_vec(), now_us));
                        }
                        Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                        Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                        Err(_) => { out.push(c.conn.reset()); c.transport = Transport::Closed; }
                    }
                }
            }
            if matches!(c.transport, Transport::Connected(_)) && c.conn.timers(now_us, &mut out) == Fate::TimedOut {
                if self.log { eprintln!("[nat] TCP {}:{dst_port}: the guest stopped answering", ip(&dst_ip)); }
                c.transport = Transport::Closed;
            }
        }
        if !self.udp.is_empty() { self.udp_buffer.resize(UDP_MAX, 0); }
        for flow in &mut self.udp {
            for _ in 0..UDP_BATCH {
                let Ok(n) = self.boundary.udp_recv(flow.id, now_us, &flow.sock, &mut self.udp_buffer) else { break };
                if self.log { eprintln!("[nat] UDP reply {} bytes -> guest port {}", n, flow.guest_port); }
                self.bytes_to_guest += n as u64;
                flow.last_activity_us = now_us;
                let udp = udp_packet(&flow.reply_src, &flow.guest_ip, flow.dst_port, flow.guest_port, &self.udp_buffer[..n]);
                self.ip_id = self.ip_id.wrapping_add(1);
                out.extend(ip_packets(17, &flow.reply_src, &flow.guest_ip, &udp, self.ip_id).iter().map(|p| ethernet(&flow.guest_mac, &GATEWAY_MAC, 0x0800, p)));
            }
        }
        let boundary = &mut self.boundary;
        self.tcp.retain(|c| { let keep = !c.closed() && now_us.wrapping_sub(c.last_activity_us) < c.idle_limit_us(); if !keep { boundary.forget(c.id); } keep });
        self.udp.retain(|f| { let keep = now_us.wrapping_sub(f.last_activity_us) < UDP_IDLE_US; if !keep { boundary.forget(f.id); } keep });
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
#[cfg(test)]
mod kernel_tests;
