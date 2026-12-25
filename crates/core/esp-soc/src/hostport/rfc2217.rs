//! A serial port over TCP: Telnet with the COM-PORT-OPTION of RFC 2217
//! (https://www.rfc-editor.org/rfc/rfc2217), as pyserial's `rfc2217://` client speaks it
//! (https://github.com/pyserial/pyserial/blob/v3.5/serial/rfc2217.py). It carries 8-bit bytes, the
//! baud rate and DTR and RTS; the listener is on loopback only, for a port has no other guard.
//!
//! The option sets one line per message, and pyserial waits for the answer before it sends the
//! next: a program that swaps DTR and RTS shows the board a state between the two for 50 ms or
//! more, where a USB port has both within a millisecond. An auto-reset circuit would let the chip
//! boot in that state. So a change of one line waits here for the other one, `SETTLE` at most.
use super::{HostPort, PortEvent, Session};
use std::io::{ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

const IAC: u8 = 255;
const DONT: u8 = 254;
const DO: u8 = 253;
const WONT: u8 = 252;
const WILL: u8 = 251;
const SB: u8 = 250;
const SE: u8 = 240;
/// Telnet options taken in both directions: BINARY (RFC 856), SUPPRESS-GO-AHEAD (RFC 858) and
/// COM-PORT-OPTION.
const BINARY: u8 = 0;
const SGA: u8 = 3;
const COM_PORT: u8 = 44;
const SET_BAUDRATE: u8 = 1;
const SET_CONTROL: u8 = 5;
/// The server's answer to command n is n + 100.
const ANSWER: u8 = 100;

/// How long a change of one line waits for the other: longer than pyserial's 50 ms between two
/// messages, shorter than the 100 ms esptool holds a line.
const SETTLE: Duration = Duration::from_millis(75);

/// Serve `port` on 127.0.0.1:`tcp` (0: any free one); returns the TCP port.
pub fn serve(tcp: u16, port: HostPort) -> std::io::Result<u16> {
    let listener = TcpListener::bind(("127.0.0.1", tcp))?;
    let tcp = listener.local_addr()?.port();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let port = port.clone();
            std::thread::spawn(move || { if let Some((session, rx)) = port.open() { let _ = client(stream, session, rx); } });
        }
    });
    Ok(tcp)
}

/// DTR and RTS as set, as the board has them, and since when they differ.
#[derive(Default)]
struct Lines { set: (bool, bool), shown: (bool, bool), since: Option<Instant> }
impl Lines {
    /// What to show the board now, if anything changed: both lines moved, or one did and the
    /// other had its time.
    fn due(&mut self, now: Instant) -> Option<(bool, bool)> {
        if self.set == self.shown { self.since = None; return None; }
        let since = *self.since.get_or_insert(now);
        let both = self.set.0 != self.shown.0 && self.set.1 != self.shown.1;
        if !both && now - since < SETTLE { return None; }
        self.since = None;
        self.shown = self.set;
        Some(self.set)
    }
}

/// The Telnet stream split into the program's bytes and its commands.
#[derive(Default)]
struct Telnet { state: Parse, sub: Vec<u8> }
#[derive(Default)]
enum Parse { #[default] Data, Iac, Negotiate(u8), Sub, SubIac }
enum Token { Negotiate(u8, u8), Sub(Vec<u8>) }
impl Telnet {
    fn feed(&mut self, b: u8, data: &mut Vec<u8>) -> Option<Token> {
        let (next, token) = match (&self.state, b) {
            (Parse::Data, IAC) => (Parse::Iac, None),
            (Parse::Data, _) => { data.push(b); (Parse::Data, None) }
            (Parse::Iac, IAC) => { data.push(IAC); (Parse::Data, None) }
            (Parse::Iac, WILL..=DONT) => (Parse::Negotiate(b), None),
            (Parse::Iac, SB) => { self.sub.clear(); (Parse::Sub, None) }
            (Parse::Iac, _) => (Parse::Data, None),
            (Parse::Negotiate(verb), _) => (Parse::Data, Some(Token::Negotiate(*verb, b))),
            (Parse::Sub, IAC) => (Parse::SubIac, None),
            (Parse::Sub, _) => { self.sub.push(b); (Parse::Sub, None) }
            (Parse::SubIac, IAC) => { self.sub.push(IAC); (Parse::Sub, None) }
            (Parse::SubIac, SE) => (Parse::Data, Some(Token::Sub(std::mem::take(&mut self.sub)))),
            (Parse::SubIac, _) => (Parse::Data, None),
        };
        self.state = next;
        token
    }
}

/// `data` with every IAC doubled.
fn escaped(data: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(data.len() + 8);
    for &b in data { v.push(b); if b == IAC { v.push(IAC); } }
    v
}

fn client(mut stream: TcpStream, session: Session, board: Receiver<Vec<u8>>) -> std::io::Result<()> {
    stream.set_nodelay(true)?;
    stream.set_read_timeout(Some(Duration::from_millis(5)))?;
    let out = std::sync::Arc::new(std::sync::Mutex::new(stream.try_clone()?));
    let to_host = out.clone();
    std::thread::spawn(move || {
        for data in board { if to_host.lock().unwrap().write_all(&escaped(&data)).is_err() { break; } }
        let _ = to_host.lock().unwrap().shutdown(std::net::Shutdown::Both);
    });
    let say = |bytes: &[u8]| out.lock().unwrap().write_all(bytes);
    for option in [BINARY, SGA, COM_PORT] { say(&[IAC, WILL, option, IAC, DO, option])?; }
    let mut telnet = Telnet::default();
    let mut lines = Lines::default();
    let mut baud = super::DEFAULT_BAUD;
    let mut buf = [0u8; 4096];
    loop {
        let n = match stream.read(&mut buf) {
            Ok(0) => return Ok(()),
            Ok(n) => n,
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => 0,
            Err(e) => return Err(e),
        };
        let mut data = Vec::new();
        for &b in &buf[..n] {
            let Some(token) = telnet.feed(b, &mut data) else { continue };
            // the bytes before a command reach the board before it does
            if !data.is_empty() { session.act(PortEvent::Data(std::mem::take(&mut data))); }
            match token {
                // offered above, so a request for one of the three needs no answer
                Token::Negotiate(verb, option) => if ![BINARY, SGA, COM_PORT].contains(&option) {
                    match verb { WILL => say(&[IAC, DONT, option])?, DO => say(&[IAC, WONT, option])?, _ => {} }
                },
                Token::Sub(sub) => {
                    let [COM_PORT, command, value @ ..] = &sub[..] else { continue };
                    let mut value = value.to_vec();
                    match (*command, &value[..]) {
                        (SET_BAUDRATE, &[a, b, c, d]) => match u32::from_be_bytes([a, b, c, d]) {
                            0 => value = baud.to_be_bytes().to_vec(),
                            new => { baud = new; session.act(PortEvent::Baud(new)); }
                        },
                        (SET_CONTROL, &[v]) => match v {
                            8 => lines.set.0 = true,
                            9 => lines.set.0 = false,
                            11 => lines.set.1 = true,
                            12 => lines.set.1 = false,
                            // a request for the state of the flow control, DTR or RTS
                            0 => value = vec![1],
                            7 => value = vec![9 - lines.set.0 as u8],
                            10 => value = vec![12 - lines.set.1 as u8],
                            _ => {}
                        },
                        // 8N1 is what the port is; the rest (data bits, parity, stop bits, masks,
                        // purge) is acknowledged and changes nothing
                        _ => {}
                    }
                    if let Some((dtr, rts)) = lines.due(Instant::now()) { session.act(PortEvent::Lines { dtr, rts }); }
                    let mut answer = vec![IAC, SB, COM_PORT, command.wrapping_add(ANSWER)];
                    answer.extend(escaped(&value));
                    answer.extend([IAC, SE]);
                    say(&answer)?;
                }
            }
        }
        if !data.is_empty() { session.act(PortEvent::Data(data)); }
        if let Some((dtr, rts)) = lines.due(Instant::now()) { session.act(PortEvent::Lines { dtr, rts }); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn telnet_carries_every_byte() {
        let mut t = Telnet::default();
        let every: Vec<u8> = (0..=255).collect();
        let mut data = Vec::new();
        for b in escaped(&every) { assert!(t.feed(b, &mut data).is_none()); }
        assert_eq!(data, every);
    }

    #[test]
    fn swapped_lines_reach_the_board_at_once_and_a_single_one_after_a_while() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut l = Lines { set: (true, false), ..Default::default() };
        assert_eq!((l.due(at(0)), l.due(at(74)), l.due(at(75))), (None, None, Some((true, false))));
        l.set = (false, false);
        assert_eq!(l.due(at(200)), None);
        l.set = (false, true);
        assert_eq!(l.due(at(250)), Some((false, true)));
        // there and back again within the time: the board saw nothing
        l.set = (true, true);
        assert_eq!(l.due(at(300)), None);
        l.set = (false, true);
        assert_eq!((l.due(at(320)), l.due(at(900))), (None, None));
    }

    /// The messages pyserial 3.5 sends for `baudrate = 115200` and `dtr = True`, and its answers.
    #[test]
    fn a_client_sets_the_port_and_gets_its_answers() {
        let port = HostPort::default();
        let tcp = serve(0, port.clone()).unwrap();
        let mut c = TcpStream::connect(("127.0.0.1", tcp)).unwrap();
        c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut offers = [0; 18];
        c.read_exact(&mut offers).unwrap();
        assert_eq!(offers[12..], [IAC, WILL, COM_PORT, IAC, DO, COM_PORT]);
        c.write_all(&[IAC, SB, COM_PORT, SET_BAUDRATE, 0, 1, 0xc2, 0, IAC, SE, b'a', IAC, SB, COM_PORT, SET_CONTROL, 8, IAC, SE, IAC, IAC]).unwrap();
        let mut answers = [0; 17];
        c.read_exact(&mut answers).unwrap();
        assert_eq!(answers, [IAC, SB, COM_PORT, 101, 0, 1, 0xc2, 0, IAC, SE, IAC, SB, COM_PORT, 105, 8, IAC, SE]);
        let mut seen = Vec::new();
        while seen.len() < 5 { seen.extend(port.take()); std::thread::sleep(Duration::from_millis(5)); }
        assert_eq!(seen, [PortEvent::Open, PortEvent::Baud(115200), PortEvent::Data(vec![b'a']), PortEvent::Data(vec![255]), PortEvent::Lines { dtr: true, rts: false }]);
        port.send(vec![1, 255]);
        let mut data = [0; 3];
        c.read_exact(&mut data).unwrap();
        assert_eq!(data, [1, 255, 255]);
    }
}
