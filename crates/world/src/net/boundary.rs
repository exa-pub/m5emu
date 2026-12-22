//! The boundary to the host's real network (docs/world/README.md, "Determinism and the real-network
//! boundary", boundary 1). Everything the host's sockets hand the NAT passes through here, so a
//! live session can be recorded and played back.
//!
//! - **Live**: real sockets, nothing kept.
//! - **Record**: real sockets; every result that reaches the emulation (a connect finishing, bytes
//!   read, bytes a socket took, a datagram) is written to the log with the emulated µs it took
//!   effect at and the flow it belongs to.
//! - **Replay**: no sockets. The NAT asks for the same operations at the same emulated µs, and
//!   gets the recorded results. What the guest sends is compared with what was sent when it was
//!   recorded; on the first difference the boundary reports the µs and the flow and closes:
//!   connects are refused and nothing more arrives.
//!
//! The NAT reads the host's sockets only at its network poll, a fixed emulated period, so what
//! the host does in wall time enters emulated time at those polls.
//!
//! The log is text, one event per line: `<µs> <kind> <flow> [<argument>]`, after a header that
//! holds the seed, the epoch and the host's resolver. Payloads are hexadecimal.

use std::collections::{BTreeMap, VecDeque};
use std::io::{self, BufRead, ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpStream, UdpSocket};
use super::endpoint::{Endpoint, Kind as EndpointKind};

const MAGIC: &str = "m5emu-boundary 1";

/// What the run was started with, as the log's header holds it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header { pub seed: u64, pub epoch_ms: u64, pub resolver: [u8; 4] }

#[derive(Clone, Debug, PartialEq, Eq)]
enum Kind {
    /// a SYN asked the host to connect: `start`, or `busy` when too many connects were running
    TcpConnect(bool),
    /// the host's connect finished: `ok` or `err`
    TcpReady(bool),
    /// the host socket took these bytes; `block` (would block) and `err` as None with a flag
    TcpWrite(Io),
    /// the host socket gave these bytes; `eof`, `err`
    TcpRead(Io),
    /// a UDP flow's socket opened (`ok`) or did not (`err`)
    UdpOpen(bool),
    /// the socket sent this datagram, or `err`
    UdpSend(Io),
    /// a datagram arrived
    UdpRecv(Vec<u8>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Io { Data(Vec<u8>), Eof, Block, Err }

#[derive(Clone, Debug, PartialEq, Eq)]
struct Event { at_us: u64, flow: u64, kind: Kind }

fn hex(data: &[u8]) -> String { data.iter().map(|b| format!("{b:02x}")).collect() }
fn unhex(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 { return None; }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect()
}
fn io_text(io: &Io) -> String { match io { Io::Data(d) => hex(d), Io::Eof => "eof".into(), Io::Block => "block".into(), Io::Err => "err".into() } }
fn io_parse(s: &str) -> Option<Io> { Some(match s { "eof" => Io::Eof, "block" => Io::Block, "err" => Io::Err, d => Io::Data(unhex(d)?) }) }
fn flag(s: &str, yes: &str, no: &str) -> Option<bool> { if s == yes { Some(true) } else if s == no { Some(false) } else { None } }

impl Event {
    fn line(&self) -> String {
        let (kind, arg) = match &self.kind {
            Kind::TcpConnect(s) => ("tcp-connect", if *s { "start".into() } else { "busy".into() }),
            Kind::TcpReady(ok) => ("tcp-ready", if *ok { "ok".into() } else { "err".into() }),
            Kind::TcpWrite(io) => ("tcp-write", io_text(io)),
            Kind::TcpRead(io) => ("tcp-read", io_text(io)),
            Kind::UdpOpen(ok) => ("udp-open", if *ok { "ok".into() } else { "err".into() }),
            Kind::UdpSend(io) => ("udp-send", io_text(io)),
            Kind::UdpRecv(d) => ("udp-recv", hex(d)),
        };
        format!("{} {} {} {}", self.at_us, kind, self.flow, arg)
    }
    fn parse(line: &str) -> Option<Event> {
        let mut f = line.split(' ');
        let at_us = f.next()?.parse().ok()?;
        let kind = f.next()?;
        let flow = f.next()?.parse().ok()?;
        let arg = f.next().unwrap_or("");
        let kind = match kind {
            "tcp-connect" => Kind::TcpConnect(flag(arg, "start", "busy")?),
            "tcp-ready" => Kind::TcpReady(flag(arg, "ok", "err")?),
            "tcp-write" => Kind::TcpWrite(io_parse(arg)?),
            "tcp-read" => Kind::TcpRead(io_parse(arg)?),
            "udp-open" => Kind::UdpOpen(flag(arg, "ok", "err")?),
            "udp-send" => Kind::UdpSend(io_parse(arg)?),
            "udp-recv" => Kind::UdpRecv(unhex(arg)?),
            _ => return None,
        };
        Some(Event { at_us, flow, kind })
    }
}

/// The recording, shared between the NAT's boundary and the machine's page input.
pub type SharedLog = std::sync::Arc<std::sync::Mutex<Box<dyn Write + Send>>>;

/// Input from the page or the HTTP API (boundary 2 of docs/world/README.md): the cycle the machine
/// applied it at and the message, text or (binary messages) hexadecimal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageEvent { pub cycle: u64, pub binary: bool, pub data: String }

/// What the machine does with page input: write it to the recording as it arrives, or ignore
/// what arrives and apply the recorded input at its cycles.
pub enum InputJournal { Record(SharedLog), Replay(VecDeque<PageEvent>) }

impl InputJournal {
    /// Note a page message applied at `cycle` (record), with its payload text.
    pub fn note(&self, cycle: u64, binary: bool, data: &str) {
        if let InputJournal::Record(log) = self {
            if let Ok(mut out) = log.lock() { let _ = writeln!(out, "{cycle} {} 0 {}", if binary { "pagebin" } else { "page" }, data.replace(['\n', '\r'], " ")); }
        }
    }
    /// The recorded input due by `cycle` (replay).
    pub fn due(&mut self, cycle: u64) -> Vec<PageEvent> {
        let InputJournal::Replay(q) = self else { return Vec::new() };
        let mut out = Vec::new();
        while q.front().is_some_and(|e| e.cycle <= cycle) { out.push(q.pop_front().unwrap()); }
        out
    }
    pub fn replaying(&self) -> bool { matches!(self, InputJournal::Replay(_)) }
}

pub fn to_hex(data: &[u8]) -> String { hex(data) }
pub fn from_hex(s: &str) -> Option<Vec<u8>> { unhex(s) }

enum Mode {
    Live,
    /// the world's own servers (`endpoint`): every flow is one of them, nothing is recorded
    Virtual { flows: BTreeMap<u64, Endpoint>, passed: bool },
    Record(SharedLog),
    Replay { flows: BTreeMap<u64, VecDeque<Event>>, diverged: bool },
}

/// The boundary between the NAT and the host's sockets.
pub struct Boundary { mode: Mode, header: Option<Header>, pub log: bool }

/// A connected TCP flow's host side: a socket when live, nothing in replay.
pub type HostTcp = Option<TcpStream>;
/// A UDP flow's host side.
pub type HostUdp = Option<UdpSocket>;

/// The world's own endpoints are state of the world and saved; the host's network is not: a
/// live boundary saves nothing (its flows refuse, in the NAT), and a recording or a replay
/// refuses.
impl emu_snap::Snap for Boundary {
    fn snap(&mut self, s: &mut emu_snap::Snapper) {
        let mut kind: u8 = match &self.mode { Mode::Live => 0, Mode::Virtual { .. } => 1, Mode::Record(_) | Mode::Replay { .. } => {
            s.fail("a run that records or replays the host's network (--record, --replay) cannot be saved in a snapshot"); return; } };
        kind.snap(s);
        match (&mut self.mode, kind) {
            (Mode::Live, 0) => {}
            (Mode::Virtual { flows, passed }, 1) => { flows.snap(s); passed.snap(s); }
            _ => s.fail("the snapshot's network boundary differs from this run's (--no-internet?)"),
        }
        self.log.snap(s);
    }
}

impl Default for Boundary { fn default() -> Self { Boundary::live() } }

impl Boundary {
    pub fn live() -> Self { Boundary { mode: Mode::Live, header: None, log: false } }
    /// The host side of the world's virtual endpoints (`endpoint`).
    pub fn virtual_endpoints() -> Self { Boundary { mode: Mode::Virtual { flows: BTreeMap::new(), passed: false }, header: None, log: false } }
    pub(super) fn endpoint(&mut self, flow: u64) -> Option<&mut Endpoint> { match &mut self.mode { Mode::Virtual { flows, .. } => flows.get_mut(&flow), _ => None } }
    /// Whether a captive portal endpoint took a POST.
    pub fn portal_passed(&self) -> bool { matches!(&self.mode, Mode::Virtual { flows, passed } if *passed || flows.values().any(|e| e.passed)) }
    /// Forget that the portal was passed.
    pub fn reopen_portal(&mut self) { if let Mode::Virtual { flows, passed } = &mut self.mode { *passed = false; for e in flows.values_mut() { e.passed = false; } } }
    /// A flow is over: the world's endpoint of it goes.
    pub fn forget(&mut self, flow: u64) { if let Mode::Virtual { flows, passed } = &mut self.mode { *passed |= flows.remove(&flow).is_some_and(|e| e.passed); } }
    /// Record to `out`, starting with `header`.
    pub fn record(out: SharedLog, header: Header) -> io::Result<Self> {
        let r = header.resolver;
        writeln!(out.lock().map_err(|_| io::Error::other("recording poisoned"))?, "{MAGIC}\nseed {}\nepoch {}\nresolver {}.{}.{}.{}", header.seed, header.epoch_ms, r[0], r[1], r[2], r[3])?;
        Ok(Boundary { mode: Mode::Record(out), header: Some(header), log: false })
    }
    /// Read a recording: its header, a boundary that plays it back, and the page input in it.
    pub fn replay(input: impl BufRead) -> Result<(Header, Self, VecDeque<PageEvent>), String> {
        let mut lines = input.lines();
        let mut next = || lines.next().transpose().map_err(|e| e.to_string());
        if next()?.as_deref() != Some(MAGIC) { return Err(format!("not a boundary recording (no \"{MAGIC}\" line)")); }
        let mut field = |name: &str| -> Result<String, String> {
            let line = next()?.unwrap_or_default();
            line.strip_prefix(name).and_then(|v| v.strip_prefix(' ')).map(str::to_string).ok_or_else(|| format!("recording: expected `{name} ...`, found {line:?}"))
        };
        let seed = field("seed")?.parse().map_err(|_| "recording: bad seed")?;
        let epoch_ms = field("epoch")?.parse().map_err(|_| "recording: bad epoch")?;
        let resolver: std::net::Ipv4Addr = field("resolver")?.parse().map_err(|_| "recording: bad resolver")?;
        let header = Header { seed, epoch_ms, resolver: resolver.octets() };
        let mut flows: BTreeMap<u64, VecDeque<Event>> = BTreeMap::new();
        let mut page = VecDeque::new();
        for (n, line) in std::iter::from_fn(|| next().transpose()).enumerate() {
            let line = line?;
            if line.is_empty() { continue; }
            let f: Vec<&str> = line.splitn(4, ' ').collect();
            if let [cycle, kind @ ("page" | "pagebin"), _, data] = f.as_slice() {
                let cycle = cycle.parse().map_err(|_| format!("recording line {}: bad cycle", n + 5))?;
                page.push_back(PageEvent { cycle, binary: *kind == "pagebin", data: data.to_string() });
                continue;
            }
            let e = Event::parse(&line).ok_or_else(|| format!("recording line {}: cannot read {:?}", n + 5, line.chars().take(80).collect::<String>()))?;
            flows.entry(e.flow).or_default().push_back(e);
        }
        Ok((header, Boundary { mode: Mode::Replay { flows, diverged: false }, header: Some(header), log: false }, page))
    }
    /// The recording's header (record and replay).
    pub fn header(&self) -> Option<Header> { self.header }
    pub fn replaying(&self) -> bool { matches!(self.mode, Mode::Replay { .. }) }
    /// True once a replay found the guest doing something else than when it was recorded.
    pub fn diverged(&self) -> bool { matches!(self.mode, Mode::Replay { diverged: true, .. }) }

    fn note(&mut self, at_us: u64, flow: u64, kind: Kind) {
        if let Mode::Record(out) = &mut self.mode {
            let line = Event { at_us, flow, kind }.line();
            let ok = out.lock().is_ok_and(|mut o| writeln!(o, "{line}").is_ok());
            if !ok { eprintln!("[world] the boundary recording cannot be written; recording stops"); self.mode = Mode::Live; }
        }
    }
    /// Flush the recording: at the end of each network poll.
    pub fn flush(&mut self) { if let Mode::Record(out) = &mut self.mode { if let Ok(mut o) = out.lock() { let _ = o.flush(); } } }

    /// The next recorded event of `flow` if `want` accepts it and it is due by `now_us`.
    fn take(&mut self, flow: u64, now_us: u64, want: impl Fn(&Kind) -> bool) -> Option<Kind> {
        let Mode::Replay { flows, diverged } = &mut self.mode else { return None };
        if *diverged { return None; }
        let q = flows.get_mut(&flow)?;
        let e = q.front()?;
        if e.at_us > now_us || !want(&e.kind) { return None; }
        q.pop_front().map(|e| e.kind)
    }
    fn diverge(&mut self, now_us: u64, flow: u64, what: String) {
        let Mode::Replay { flows, diverged } = &mut self.mode else { return };
        if *diverged { return; }
        *diverged = true;
        let expected = flows.get(&flow).and_then(|q| q.front()).map_or("nothing more".to_string(), |e| e.line().chars().take(120).collect());
        eprintln!("[world] replay diverged at {now_us} µs, flow {flow}: the guest {what}; the recording has {expected}. The network to the host is closed from here.");
    }

    // ---------------------------------------------------------------- TCP

    /// A SYN asks the host to connect `flow` to `addr`; `start` begins it (live). False: no
    /// connect could be started (too many running, or the replay says so).
    pub fn tcp_connect<T>(&mut self, flow: u64, now_us: u64, dst: &[u8; 4], start: impl FnOnce() -> Option<T>) -> Option<Option<T>> {
        match &mut self.mode {
            Mode::Virtual { flows, .. } => { flows.insert(flow, Endpoint::new(EndpointKind::of(dst)?, false)); Some(None) }
            Mode::Replay { .. } => match self.take(flow, now_us, |k| matches!(k, Kind::TcpConnect(_))) {
                Some(Kind::TcpConnect(true)) => Some(None),
                Some(_) => None,
                None => { self.diverge(now_us, flow, "opened a TCP connection".into()); None }
            },
            _ => {
                let pending = start();
                self.note(now_us, flow, Kind::TcpConnect(pending.is_some()));
                pending.map(Some)
            }
        }
    }
    /// Whether the host's connect of `flow` has finished: `poll` asks the live worker.
    pub fn tcp_ready(&mut self, flow: u64, now_us: u64, poll: impl FnOnce() -> Option<io::Result<TcpStream>>) -> Option<io::Result<HostTcp>> {
        if self.endpoint(flow).is_some() { return Some(Ok(None)); }
        if self.replaying() {
            return match self.take(flow, now_us, |k| matches!(k, Kind::TcpReady(_))) {
                Some(Kind::TcpReady(true)) => Some(Ok(None)),
                Some(_) => Some(Err(ErrorKind::ConnectionRefused.into())),
                None if self.diverged() => Some(Err(ErrorKind::ConnectionRefused.into())),
                None => None,
            };
        }
        let result = poll()?;
        self.note(now_us, flow, Kind::TcpReady(result.is_ok()));
        Some(result.map(Some))
    }
    /// The host side of `flow` as a reader and writer at `now_us`.
    pub fn tcp<'a>(&'a mut self, flow: u64, now_us: u64, sock: &'a mut HostTcp) -> TcpIo<'a> { TcpIo { b: self, flow, now_us, sock } }

    // ---------------------------------------------------------------- UDP

    /// Open the host socket of UDP `flow` with `open` (live).
    pub fn udp_open(&mut self, flow: u64, now_us: u64, dst: &[u8; 4], open: impl FnOnce() -> Option<UdpSocket>) -> Option<HostUdp> {
        if let Mode::Virtual { flows, .. } = &mut self.mode { flows.insert(flow, Endpoint::new(EndpointKind::of(dst)?, true)); return Some(None); }
        if self.replaying() {
            return match self.take(flow, now_us, |k| matches!(k, Kind::UdpOpen(_))) {
                Some(Kind::UdpOpen(true)) => Some(None),
                Some(_) => None,
                None => { self.diverge(now_us, flow, "opened a UDP flow".into()); None }
            };
        }
        let sock = open();
        self.note(now_us, flow, Kind::UdpOpen(sock.is_some()));
        sock.map(Some)
    }
    pub fn udp_send(&mut self, flow: u64, now_us: u64, sock: &HostUdp, data: &[u8]) -> io::Result<usize> {
        if let Some(e) = self.endpoint(flow) { return Ok(e.write(data, now_us)); }
        if self.replaying() {
            return match self.take(flow, now_us, |k| matches!(k, Kind::UdpSend(_))) {
                Some(Kind::UdpSend(Io::Data(d))) if d == data => Ok(d.len()),
                Some(Kind::UdpSend(Io::Data(_))) | None => { self.diverge(now_us, flow, format!("sent a different datagram ({} bytes)", data.len())); Err(ErrorKind::NotConnected.into()) }
                Some(_) => Err(ErrorKind::Other.into()),
            };
        }
        let r = match sock { Some(s) => s.send(data), None => Err(ErrorKind::NotConnected.into()) };
        self.note(now_us, flow, Kind::UdpSend(match &r { Ok(n) => Io::Data(data[..*n].to_vec()), Err(_) => Io::Err }));
        r
    }
    pub fn udp_recv(&mut self, flow: u64, now_us: u64, sock: &HostUdp, buf: &mut [u8]) -> io::Result<usize> {
        if let Some(e) = self.endpoint(flow) { return e.read(buf, now_us).ok_or_else(|| ErrorKind::WouldBlock.into()); }
        if self.replaying() {
            return match self.take(flow, now_us, |k| matches!(k, Kind::UdpRecv(_))) {
                Some(Kind::UdpRecv(d)) => { let n = d.len().min(buf.len()); buf[..n].copy_from_slice(&d[..n]); Ok(n) }
                _ => Err(ErrorKind::WouldBlock.into()),
            };
        }
        let r = match sock { Some(s) => s.recv(buf), None => Err(ErrorKind::WouldBlock.into()) };
        if let Ok(n) = r { self.note(now_us, flow, Kind::UdpRecv(buf[..n].to_vec())); }
        r
    }
}

/// A TCP flow's host side for one network poll.
pub struct TcpIo<'a> { b: &'a mut Boundary, flow: u64, now_us: u64, sock: &'a mut HostTcp }

impl TcpIo<'_> {
    pub fn shutdown_write(&mut self) { if let Some(s) = self.sock { let _ = s.shutdown(std::net::Shutdown::Write); } }
}

fn kind_of(e: &io::Error) -> Io { if e.kind() == ErrorKind::WouldBlock { Io::Block } else { Io::Err } }

impl Write for TcpIo<'_> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let (flow, now) = (self.flow, self.now_us);
        if let Some(e) = self.b.endpoint(flow) { return Ok(e.write(data, now)); }
        if self.b.replaying() {
            return match self.b.take(flow, now, |k| matches!(k, Kind::TcpWrite(_))) {
                Some(Kind::TcpWrite(Io::Data(d))) if data.starts_with(&d) => Ok(d.len()),
                Some(Kind::TcpWrite(Io::Block)) => Err(ErrorKind::WouldBlock.into()),
                Some(Kind::TcpWrite(Io::Err | Io::Eof)) => Err(ErrorKind::BrokenPipe.into()),
                _ if self.b.diverged() => Err(ErrorKind::BrokenPipe.into()),
                _ => { self.b.diverge(now, flow, format!("sent {} other bytes ({})", data.len(), hex(&data[..data.len().min(16)]))); Err(ErrorKind::BrokenPipe.into()) }
            };
        }
        let r = match self.sock { Some(s) => s.write(data), None => Err(ErrorKind::NotConnected.into()) };
        if !matches!(&r, Err(e) if e.kind() == ErrorKind::Interrupted) {
            self.b.note(now, flow, Kind::TcpWrite(match &r { Ok(n) => Io::Data(data[..*n].to_vec()), Err(e) => kind_of(e) }));
        }
        r
    }
    fn flush(&mut self) -> io::Result<()> { Ok(()) }
}

impl Read for TcpIo<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let (flow, now) = (self.flow, self.now_us);
        if let Some(e) = self.b.endpoint(flow) { return e.read(buf, now).ok_or_else(|| ErrorKind::WouldBlock.into()); }
        if self.b.replaying() {
            return match self.b.take(flow, now, |k| matches!(k, Kind::TcpRead(_))) {
                Some(Kind::TcpRead(Io::Data(d))) if d.len() <= buf.len() => { buf[..d.len()].copy_from_slice(&d); Ok(d.len()) }
                Some(Kind::TcpRead(Io::Data(d))) => { self.b.diverge(now, flow, format!("had room for {} bytes, not {}", buf.len(), d.len())); Err(ErrorKind::BrokenPipe.into()) }
                Some(Kind::TcpRead(Io::Eof)) => Ok(0),
                Some(_) => Err(ErrorKind::ConnectionReset.into()),
                None => Err(ErrorKind::WouldBlock.into()),
            };
        }
        let r = match self.sock { Some(s) => s.read(buf), None => Err(ErrorKind::WouldBlock.into()) };
        match &r {
            Ok(0) => self.b.note(now, flow, Kind::TcpRead(Io::Eof)),
            Ok(n) => self.b.note(now, flow, Kind::TcpRead(Io::Data(buf[..*n].to_vec()))),
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => {}
            Err(_) => self.b.note(now, flow, Kind::TcpRead(Io::Err)),
        }
        r
    }
}

/// Where the host's sockets would connect: for log lines.
pub fn describe(addr: &SocketAddr) -> String { addr.to_string() }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_round_trip_through_their_text() {
        for kind in [Kind::TcpConnect(true), Kind::TcpConnect(false), Kind::TcpReady(true), Kind::TcpReady(false),
                     Kind::TcpWrite(Io::Data(vec![1, 2, 0xff])), Kind::TcpWrite(Io::Block), Kind::TcpRead(Io::Eof), Kind::TcpRead(Io::Err),
                     Kind::UdpOpen(true), Kind::UdpSend(Io::Data(vec![0x45])), Kind::UdpRecv(vec![]), Kind::UdpRecv(vec![9, 8])] {
            let e = Event { at_us: 12_345, flow: 7, kind };
            assert_eq!(Event::parse(&e.line()), Some(e));
        }
    }

    #[derive(Clone, Default)]
    struct Shared(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);
    impl Write for Shared {
        fn write(&mut self, b: &[u8]) -> io::Result<usize> { self.0.lock().unwrap().extend_from_slice(b); Ok(b.len()) }
        fn flush(&mut self) -> io::Result<()> { Ok(()) }
    }

    #[test]
    fn a_recording_plays_back_at_the_same_microseconds_and_catches_a_different_guest() {
        let header = Header { seed: 42, epoch_ms: 1_765_200_000_000, resolver: [10, 0, 0, 1] };
        let out = Shared::default();
        let mut rec = Boundary::record(std::sync::Arc::new(std::sync::Mutex::new(Box::new(out.clone()))), header).unwrap();
        // what a live session would have seen: a connect, a reply, a datagram
        rec.note(500, 1, Kind::TcpConnect(true));
        rec.note(1_000, 1, Kind::TcpReady(true));
        rec.note(1_500, 1, Kind::TcpWrite(Io::Data(b"GET".to_vec())));
        rec.note(2_000, 1, Kind::TcpRead(Io::Data(b"200".to_vec())));
        rec.note(2_000, 2, Kind::UdpOpen(true));
        rec.note(2_000, 2, Kind::UdpSend(Io::Data(vec![1, 2])));
        rec.note(2_500, 2, Kind::UdpRecv(vec![3]));
        rec.flush();
        let text = out.0.lock().unwrap().clone();
        let (h, mut b, _) = Boundary::replay(&text[..]).unwrap();
        assert_eq!(h, header);
        assert_eq!(b.tcp_connect(1, 500, &[1, 1, 1, 1], || -> Option<()> { panic!("no host in replay") }), Some(None));
        assert!(b.tcp_ready(1, 999, || panic!()).is_none(), "not before its µs");
        assert!(matches!(b.tcp_ready(1, 1_000, || panic!()), Some(Ok(None))));
        let mut sock = None;
        assert_eq!(b.tcp(1, 1_500, &mut sock).write(b"GET /").unwrap(), 3, "the socket took what it took then");
        let mut buf = [0; 16];
        assert_eq!(b.tcp(1, 1_500, &mut sock).read(&mut buf).unwrap_err().kind(), ErrorKind::WouldBlock);
        assert_eq!(b.tcp(1, 2_000, &mut sock).read(&mut buf).unwrap(), 3);
        assert_eq!(&buf[..3], b"200");
        assert!(matches!(b.udp_open(2, 2_000, &[1, 1, 1, 1], || panic!()), Some(None)));
        assert_eq!(b.udp_send(2, 2_000, &None, &[1, 2]).unwrap(), 2);
        assert_eq!(b.udp_recv(2, 2_500, &None, &mut buf).unwrap(), 1);
        assert!(!b.diverged());
        // another guest: the flow sends something else
        let (_, mut b, _) = Boundary::replay(&text[..]).unwrap();
        b.tcp_connect(1, 500, &[1, 1, 1, 1], || -> Option<()> { None });
        b.tcp_ready(1, 1_000, || None);
        assert!(b.tcp(1, 1_500, &mut sock).write(b"PUT").is_err());
        assert!(b.diverged());
        assert!(b.tcp_ready(1, 2_000, || None).is_some_and(|r| r.is_err()), "closed after a divergence");
    }
}
