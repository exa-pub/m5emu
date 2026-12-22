//! Virtual endpoints (docs/world/network.md): servers inside the world, at addresses on the
//! emulated network, for tests that must not depend on the host's network. They answer at the
//! network's polls in emulated time, so a run with them repeats exactly.
//!
//! | Address    | TCP                                       | UDP                                      |
//! |------------|-------------------------------------------|------------------------------------------|
//! | 10.0.2.100 | source: sends without end                 | source: after a first datagram, 1400-byte datagrams at 10 Mbit/s |
//! | 10.0.2.101 | sink: takes everything                    | sink                                     |
//! | 10.0.2.102 | echo                                      | echo                                     |
//! | 10.0.2.103 | HTTP/1.0: `GET /N` answers N bytes        | -                                        |
//!
//! Any port. The bytes a source sends count up from 0 (mod 256), from the start of the stream.

use std::collections::VecDeque;

/// The first endpoint's address; the four are consecutive.
pub const FIRST: [u8; 4] = [10, 0, 2, 100];
/// The rate of the UDP source.
const UDP_SOURCE_BPS: u64 = 10_000_000;
const UDP_DATAGRAM: usize = 1400;
/// What an HTTP request's header and an echo's unread bytes may take.
const REQUEST_MAX: usize = 16_384;
const ECHO_MAX: usize = 65_536;

/// The captive portal's address (`net captive on`).
pub const PORTAL: [u8; 4] = [10, 0, 2, 104];

pub fn is_endpoint(ip: &[u8; 4]) -> bool { ip[..3] == FIRST[..3] && (FIRST[3]..FIRST[3] + 5).contains(&ip[3]) }

#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub enum Kind { Source, Sink, Echo, Http, Portal }

impl Kind {
    pub fn of(ip: &[u8; 4]) -> Option<Kind> {
        if !is_endpoint(ip) { return None; }
        Some([Kind::Source, Kind::Sink, Kind::Echo, Kind::Http, Kind::Portal][(ip[3] - FIRST[3]) as usize])
    }
}

/// One flow to an endpoint: what it will send and what it has been sent.
#[derive(Debug, emu_snap::Snap)]
pub struct Endpoint {
    kind: Kind,
    udp: bool,
    /// bytes a TCP source has sent so far (the pattern's offset)
    sent: u64,
    /// what is waiting to go to the guest (echo, HTTP)
    out: VecDeque<u8>,
    /// the HTTP request so far, and whether the response is out
    request: Vec<u8>,
    answered: bool,
    /// the bytes of an HTTP response's body still to send, the pattern from `sent` on
    body: u64,
    /// the UDP source's start and the bytes it has sent
    udp_start_us: Option<u64>,
    udp_datagrams: VecDeque<Vec<u8>>,
    /// the portal took a POST: the station may pass
    pub passed: bool,
}

fn pattern(from: u64, buf: &mut [u8]) { for (i, b) in buf.iter_mut().enumerate() { *b = (from + i as u64) as u8; } }

impl Endpoint {
    pub fn new(kind: Kind, udp: bool) -> Self {
        Endpoint { kind, udp, sent: 0, out: VecDeque::new(), request: Vec::new(), answered: false, body: 0, udp_start_us: None, udp_datagrams: VecDeque::new(), passed: false }
    }
    /// A request's header, as far as it came; only its last bytes are kept of one that never ends.
    fn request_in(&mut self, data: &[u8]) {
        self.request.extend_from_slice(data);
        if self.request.len() > REQUEST_MAX { self.request.drain(..self.request.len() - REQUEST_MAX); }
    }
    /// A server that says what a test wants: `n` bytes, then the end of the stream if it `closes`.
    #[cfg(test)]
    pub fn say(&mut self, n: usize, closes: bool) { self.out.extend(std::iter::repeat_n(0, n)); self.answered |= closes; }
    /// The guest sent `data`: how much the endpoint takes.
    pub fn write(&mut self, data: &[u8], now_us: u64) -> usize {
        match (self.kind, self.udp) {
            // what the guest does not take back in time stops the echo's reading
            (Kind::Echo, false) => { let n = data.len().min(ECHO_MAX - self.out.len()); self.out.extend(&data[..n]); return n; }
            (Kind::Echo, true) => if self.udp_datagrams.len() < 64 { self.udp_datagrams.push_back(data.to_vec()); },
            (Kind::Source, true) => { self.udp_start_us.get_or_insert(now_us); }
            (Kind::Portal, false) if !self.answered => {
                self.request_in(data);
                if self.request.windows(4).any(|w| w == b"\r\n\r\n") {
                    let post = self.request.starts_with(b"POST");
                    let response: &[u8] = if post {
                        self.passed = true;
                        b"HTTP/1.0 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 9\r\n\r\nlogged in"
                    } else {
                        b"HTTP/1.0 302 Found\r\nLocation: http://10.0.2.104/login\r\nContent-Length: 0\r\n\r\n"
                    };
                    self.out.extend(response);
                    self.answered = true;
                }
            }
            (Kind::Http, false) if !self.answered => {
                self.request_in(data);
                if let Some(end) = self.request.windows(4).position(|w| w == b"\r\n\r\n") {
                    let head = String::from_utf8_lossy(&self.request[..end]).into_owned();
                    let n: Option<u64> = head.split_whitespace().nth(1).and_then(|p| p.trim_start_matches('/').parse().ok());
                    let response = match n {
                        Some(n) => {
                            self.body = n;
                            format!("HTTP/1.0 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {n}\r\n\r\n").into_bytes()
                        }
                        None => b"HTTP/1.0 404 Not Found\r\nContent-Length: 0\r\n\r\n".to_vec(),
                    };
                    self.out.extend(response);
                    self.answered = true;
                }
            }
            _ => {}
        }
        data.len()
    }
    /// What the endpoint sends the guest now, into `buf`: Some(0) is the end of the stream, None
    /// nothing for now.
    pub fn read(&mut self, buf: &mut [u8], now_us: u64) -> Option<usize> {
        if self.udp {
            if self.kind == Kind::Source {
                let start = self.udp_start_us?;
                let due = (now_us - start) * UDP_SOURCE_BPS / 8_000_000;
                if self.sent + UDP_DATAGRAM as u64 > due { return None; }
                let n = UDP_DATAGRAM.min(buf.len());
                pattern(self.sent, &mut buf[..n]);
                self.sent += n as u64;
                return Some(n);
            }
            let d = self.udp_datagrams.pop_front()?;
            let n = d.len().min(buf.len());
            buf[..n].copy_from_slice(&d[..n]);
            return Some(n);
        }
        match self.kind {
            Kind::Source => { pattern(self.sent, buf); self.sent += buf.len() as u64; Some(buf.len()) }
            Kind::Sink => None,
            Kind::Echo | Kind::Http | Kind::Portal => {
                if self.out.is_empty() && self.body > 0 {
                    let n = self.body.min(buf.len() as u64) as usize;
                    pattern(self.sent, &mut buf[..n]);
                    self.sent += n as u64; self.body -= n as u64;
                    return Some(n);
                }
                if self.out.is_empty() { return if self.kind != Kind::Echo && self.answered { Some(0) } else { None }; }
                let n = self.out.len().min(buf.len());
                for (i, b) in self.out.drain(..n).enumerate() { buf[i] = b; }
                Some(n)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoints_by_address() {
        assert_eq!(Kind::of(&[10, 0, 2, 100]), Some(Kind::Source));
        assert_eq!(Kind::of(&[10, 0, 2, 103]), Some(Kind::Http));
        assert_eq!(Kind::of(&[10, 0, 2, 104]), Some(Kind::Portal));
        assert_eq!(Kind::of(&[10, 0, 2, 105]), None);
        assert_eq!(Kind::of(&[1, 1, 1, 1]), None);
    }

    #[test]
    fn http_answers_the_bytes_asked_for_then_closes() {
        let mut e = Endpoint::new(Kind::Http, false);
        assert_eq!(e.read(&mut [0; 16], 0), None);
        e.write(b"GET /5 HTTP/1.0\r\nHost: x\r\n\r\n", 0);
        let mut buf = [0; 256];
        let n = e.read(&mut buf, 0).unwrap();
        let text = String::from_utf8_lossy(&buf[..n]);
        assert!(text.starts_with("HTTP/1.0 200 OK") && text.contains("Content-Length: 5"));
        assert!(text.ends_with("\r\n\r\n"));
        assert_eq!(e.read(&mut buf, 0), Some(5));
        assert_eq!(&buf[..5], &[0, 1, 2, 3, 4]);
        assert_eq!(e.read(&mut buf, 0), Some(0), "then the end of the stream");
        // a size no host has: the body is made as it goes
        let mut e = Endpoint::new(Kind::Http, false);
        e.write(b"GET /18446744073709551615 HTTP/1.0\r\n\r\n", 0);
        e.read(&mut buf, 0);
        assert_eq!(e.read(&mut buf, 0), Some(256));
    }

    #[test]
    fn the_udp_source_paces_itself() {
        let mut e = Endpoint::new(Kind::Source, true);
        let mut buf = [0; 2048];
        assert_eq!(e.read(&mut buf, 0), None, "silent until it hears from the guest");
        e.write(b"go", 1_000);
        assert_eq!(e.read(&mut buf, 1_000), None);
        // 10 Mbit/s: 1400 bytes every 1120 µs
        assert_eq!(e.read(&mut buf, 2_120), Some(1400));
        assert_eq!(e.read(&mut buf, 2_120), None);
    }
}
