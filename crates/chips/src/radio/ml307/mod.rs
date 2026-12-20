//! China Mobile IoT's ML307R LTE Cat.1 module at the level of its AT commands on a UART: the
//! identification, SIM, registration and signal queries a driver asks, the default PDP context,
//! and the module's own HTTP client (`AT+MHTTP*`) and TCP sockets (`AT+MIP*`), which go into the
//! world's network through the module's own IP stack (`world::net::stack`). The network is the
//! operator's: a `VirtualNet` of the module's own, closed unless the emulator gives it a way to
//! the host's network (`--internet`).
//!
//! The commands and the form of every answer are those the driver xiaozhi boards use parses,
//! 78/esp-ml307 ([at_uart.cc], [at_modem.cc], [ml307_at_modem.cc], [ml307_http.cc],
//! [ml307_tcp.cc]):
//! - framing: a command ends with CR; an answer is `\r\n<line>\r\n` … `\r\nOK\r\n` or
//!   `\r\nERROR\r\n`; a line starting with `+` is a result or URC, any other line is the
//!   command's response text (`AT+CGMR`); `>` asks for the data of a command that takes it;
//! - baud: the driver probes `AT` at 115200 first, then sets 921600 with `AT+IPR`
//!   ([at_uart.cc L422](https://github.com/78/esp-ml307/blob/e05390b934c43eca1a4c5a6e7eacb2e99b91bd43/src/at_uart.cc#L422),
//!   [L460](https://github.com/78/esp-ml307/blob/e05390b934c43eca1a4c5a6e7eacb2e99b91bd43/src/at_uart.cc#L460));
//!   bytes at another rate are framing errors the module drops;
//! - `AT+CGMR` answers the revision as bare text, which the driver matches on `ML307`
//!   ([at_modem.cc L22-L39](https://github.com/78/esp-ml307/blob/e05390b934c43eca1a4c5a6e7eacb2e99b91bd43/src/at_modem.cc#L22-L39));
//!   `ML307R-DL-MBRH0S00` is what an ML307R reported in a xiaozhi log
//!   ([xinnan-tech/xiaozhi-esp32-server#2077](https://github.com/xinnan-tech/xiaozhi-esp32-server/issues/2077));
//! - `+CPIN: READY`, `+CEREG: <n>,<stat>,"<tac>","<ci>",<AcT>` (3GPP TS 27.007 §10.1.22; the
//!   driver takes stat 1 or 5 as registered), `+MIPCALL: <cid>,1,"<ip>"` for the default PDP
//!   context ([ml307_at_modem.cc L43-L49](https://github.com/78/esp-ml307/blob/e05390b934c43eca1a4c5a6e7eacb2e99b91bd43/src/ml307/ml307_at_modem.cc#L43-L49)),
//!   `+CGSN: "<imei>"`, `+MCCID: <iccid>`, `+COPS: 0,0,"<name>",7`, `+CSQ: <rssi>,99`;
//! - HTTP: `AT+MHTTPCREATE="<scheme>://<host>"` answers `+MHTTPCREATE: <id>`; `AT+MHTTPCFG`
//!   (`ssl`, `chunked`, `encoding` <in>,<out>: 1 = hexadecimal), `AT+MHTTPHEADER=<id>,<more>,<len>,"<line>"`,
//!   `AT+MHTTPCONTENT=<id>,<more>,<len>` (then `>` and the bytes), `AT+MHTTPREQUEST=<id>,<method>,0,<path>`;
//!   the answer comes as `+MHTTPURC: "header",<id>,<code>,<len>,<headers>`, then
//!   `+MHTTPURC: "content",<id>,<total>,<sum>,<cur>,<data>`, or `+MHTTPURC: "err",<id>,<code>`
//!   with 1 lookup failed, 2 connect failed, 4 TLS handshake failed, 5 connection lost
//!   ([ml307_http.cc L13-L70](https://github.com/78/esp-ml307/blob/e05390b934c43eca1a4c5a6e7eacb2e99b91bd43/src/ml307/ml307_http.cc#L13-L70),
//!   [L414-L421](https://github.com/78/esp-ml307/blob/e05390b934c43eca1a4c5a6e7eacb2e99b91bd43/src/ml307/ml307_http.cc#L414-L421));
//! - TCP: `AT+MIPSTATE=<id>` (`+MIPSTATE: <id>,…,"<state>"`, the state fifth),
//!   `AT+MIPCFG`, `AT+MIPOPEN=<id>,"TCP","<host>",<port>,,0` then `+MIPOPEN: <id>,<0 or error>`,
//!   `AT+MIPSEND=<id>,<len>,<hex>` then `+MIPSEND: <id>,<len>`, data in as
//!   `+MIPURC: "rtcp",<id>,<len>,<hex>`, the peer's close as `+MIPURC: "disconn",<id>,<reason>`,
//!   `AT+MIPCLOSE=<id>` then `+MIPCLOSE: <id>`
//!   ([ml307_tcp.cc L11-L55](https://github.com/78/esp-ml307/blob/e05390b934c43eca1a4c5a6e7eacb2e99b91bd43/src/ml307/ml307_tcp.cc#L11-L55)).
//!
//! Guesses (the module's AT manual is not public; listed in the README): no command echo; an
//! answer 1 ms after the command's CR; the module answers from power-on and is registered at
//! once, with RSSI 25 (CSQ) on an operator named "CHINA MOBILE"; the IMEI and ICCID are made up;
//! the HTTP client sends HTTP/1.1 with `Host`, the headers given and `Content-Length`, and hands
//! the body on in pieces of 1024 bytes; error codes of a failed socket open (2) and of a
//! disconnect (1); `AT+MHTTPDEL` of an unused instance answers ERROR. TLS is not modelled: a
//! connection that asks for it fails its handshake once TCP is up.
//!
//! [at_uart.cc]: https://github.com/78/esp-ml307/blob/e05390b934c43eca1a4c5a6e7eacb2e99b91bd43/src/at_uart.cc
//! [at_modem.cc]: https://github.com/78/esp-ml307/blob/e05390b934c43eca1a4c5a6e7eacb2e99b91bd43/src/at_modem.cc
//! [ml307_at_modem.cc]: https://github.com/78/esp-ml307/blob/e05390b934c43eca1a4c5a6e7eacb2e99b91bd43/src/ml307/ml307_at_modem.cc
//! [ml307_http.cc]: https://github.com/78/esp-ml307/blob/e05390b934c43eca1a4c5a6e7eacb2e99b91bd43/src/ml307/ml307_http.cc
//! [ml307_tcp.cc]: https://github.com/78/esp-ml307/blob/e05390b934c43eca1a4c5a6e7eacb2e99b91bd43/src/ml307/ml307_tcp.cc
use super::{TxLine, UartPart};
use world::net::stack::{Event, SocketId, Stack};
use world::net::VirtualNet;

/// What `AT+CGMR` answers (an ML307R's, from a xiaozhi log; see the module's description).
pub const REVISION: &str = "ML307R-DL-MBRH0S00";
/// The rate the module listens at after power-on (the driver's first probe).
pub const POWER_ON_BAUD: u32 = 115_200;
/// Made-up identities, valid in form: an IMEI with its Luhn digit, an ICCID of 20 digits.
pub const IMEI: &str = "860000000000009";
pub const ICCID: &str = "89860000000000000000";
pub const OPERATOR: &str = "CHINA MOBILE";
/// Guesses: how long the module takes to answer a command; the signal it reports.
const ANSWER_US: u64 = 1_000;
const RSSI: u8 = 25;
/// How often the module's IP stack takes in what its network sends.
const POLL_US: u64 = 1_000;
const HTTP_INSTANCES: usize = 4;
const SOCKETS: usize = 6;
/// The largest chunk of a chunked HTTP body the model waits for whole (**guess**: the modem's
/// buffer is not documented; it streams far smaller pieces).
const MAX_CHUNK: usize = 16 << 20;
const CONTENT_PIECE: usize = 1024;

#[derive(Clone, Copy, PartialEq, Eq, Debug, emu_snap::Snap)]
enum HttpState { Idle, Resolving(u32), Connecting(SocketId), Waiting(SocketId), Done }

#[derive(emu_snap::Snap)]
struct Http {
    host: String,
    port: u16,
    ssl: bool,
    hex_in: bool,
    hex_out: bool,
    headers: Vec<String>,
    content: Vec<u8>,
    method: u8,
    path: String,
    state: HttpState,
    /// the response so far: the head until it is complete, then the body's framing
    response: Vec<u8>,
    head_done: bool,
    content_length: Option<usize>,
    chunked: bool,
    /// body bytes reported so far
    sum: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, emu_snap::Snap)]
enum SockState { Initial, Resolving(u32), Connecting(SocketId), Connected(SocketId) }

#[derive(emu_snap::Snap)]
struct Sock { host: String, port: u16, ssl: bool, hex: bool, state: SockState }

/// What the bytes after `>` are for.
#[derive(Clone, Copy, PartialEq, Eq, Debug, emu_snap::Snap)]
enum DataFor { HttpContent(usize) }

#[derive(emu_snap::Snap)]
pub struct Ml307 {
    powered: bool,
    baud: u32,
    line: Vec<u8>,
    /// the command line ended with CR: an LF right after it belongs to it
    after_cr: bool,
    /// raw bytes awaited after `>`: for what, how many, what came so far
    data: Option<(DataFor, usize, Vec<u8>)>,
    tx: TxLine,
    stack: Stack,
    cereg: u8,
    cfun: u8,
    http: Vec<Option<Http>>,
    sockets: Vec<Option<Sock>>,
    last_poll_us: u64,
    now_us: u64,
    debug: bool,
    pub commands: u64,
    pub http_requests: u64,
}

impl Default for Ml307 { fn default() -> Self { Self::new() } }

fn hex(data: &[u8]) -> String { data.iter().map(|b| format!("{b:02X}")).collect() }
fn unhex(s: &str) -> Vec<u8> {
    let v = |c: u8| match c { b'0'..=b'9' => c - b'0', b'a'..=b'f' => c - b'a' + 10, b'A'..=b'F' => c - b'A' + 10, _ => 0 };
    s.as_bytes().chunks(2).filter(|c| c.len() == 2).map(|c| v(c[0]) << 4 | v(c[1])).collect()
}
/// The arguments of a command: split at commas outside quotes, quotes removed.
fn args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let (mut cur, mut quoted) = (String::new(), false);
    for c in s.chars() {
        match c {
            '"' => quoted = !quoted,
            ',' if !quoted => out.push(std::mem::take(&mut cur)),
            c => cur.push(c),
        }
    }
    out.push(cur);
    out
}
fn num(a: &[String], i: usize) -> Option<usize> { a.get(i)?.trim().parse().ok() }

impl Ml307 {
    pub fn new() -> Self {
        Ml307 { powered: true, baud: POWER_ON_BAUD, line: Vec::new(), after_cr: false, data: None, tx: TxLine::default(), stack: Stack::new(VirtualNet::new(false)),
                cereg: 0, cfun: 1, http: (0..HTTP_INSTANCES).map(|_| None).collect(), sockets: (0..SOCKETS).map(|_| None).collect(),
                last_poll_us: 0, now_us: 0, debug: false, commands: 0, http_requests: 0 }
    }
    pub fn baud(&self) -> u32 { self.baud }
    /// The address of the default PDP context: the module's on the operator's network.
    pub fn address(&self) -> String { let a = self.stack.address(); format!("{}.{}.{}.{}", a[0], a[1], a[2], a[3]) }

    fn send(&mut self, at_us: u64, text: &str) {
        if self.debug { eprintln!("[ml307] << {}", text.trim_end().replace("\r\n", " | ")); }
        let baud = self.baud;
        self.tx.send(at_us, baud, text.as_bytes());
    }
    /// Lines of a command's answer, then OK or ERROR, after the answer time.
    fn answer(&mut self, lines: &[String], ok: bool) {
        let mut t = String::new();
        for l in lines { t.push_str("\r\n"); t.push_str(l); t.push_str("\r\n"); }
        t.push_str(if ok { "\r\nOK\r\n" } else { "\r\nERROR\r\n" });
        let at = self.now_us + ANSWER_US;
        self.send(at, &t);
    }
    fn ok(&mut self) { self.answer(&[], true); }
    fn error(&mut self) { self.answer(&[], false); }
    /// An unsolicited result: after whatever is queued.
    fn urc(&mut self, line: &str) {
        let at = self.now_us + ANSWER_US;
        self.send(at, &format!("\r\n{line}\r\n"));
    }
    fn registered(&self) -> bool { self.powered && self.cfun == 1 }

    fn command(&mut self, cmd: &str) {
        self.commands += 1;
        if self.debug { eprintln!("[ml307] >> {cmd}"); }
        let upper = cmd.to_ascii_uppercase();
        let Some(rest) = upper.strip_prefix("AT") else { self.error(); return };
        // the name as typed, the arguments in the original case
        let body = &cmd[2..];
        let (name, query, arg) = match body.find('=') {
            Some(i) => (rest[..i].to_string(), false, body[i + 1..].to_string()),
            None => match rest.strip_suffix('?') { Some(n) => (n.to_string(), true, String::new()), None => (rest.to_string(), false, String::new()) },
        };
        let a = args(&arg);
        let reg = self.registered();
        match (name.as_str(), query) {
            ("", _) | ("E0", _) | ("E1", _) | ("&W", _) => self.ok(),
            ("+IPR", false) => match num(&a, 0) {
                Some(b) if b >= 1200 => { self.ok(); self.baud = b as u32; }
                _ => self.error(),
            },
            ("+IPR", true) => { let b = self.baud; self.answer(&[format!("+IPR: {b}")], true) }
            ("+CGMR", _) => self.answer(&[REVISION.to_string()], true),
            ("+CGMM", _) => self.answer(&["ML307R".to_string()], true),
            ("+CPIN", true) => self.answer(&["+CPIN: READY".to_string()], true),
            ("+CEREG", false) => match num(&a, 0) { Some(n) if n <= 5 => { self.cereg = n as u8; self.ok() } _ => self.error() },
            ("+CEREG", true) => { let l = self.cereg_line(true); self.answer(&[l], true) }
            ("+CGSN", _) => self.answer(&[if a.first().map(String::as_str) == Some("1") { format!("+CGSN: \"{IMEI}\"") } else { IMEI.to_string() }], true),
            ("+MCCID", _) => self.answer(&[format!("+MCCID: {ICCID}")], true),
            ("+ICCID", _) => self.answer(&[format!("+ICCID: {ICCID}")], true),
            ("+COPS", true) => self.answer(&[if reg { format!("+COPS: 0,0,\"{OPERATOR}\",7") } else { "+COPS: 0".to_string() }], true),
            ("+CSQ", _) => self.answer(&[format!("+CSQ: {},99", if reg { RSSI } else { 99 })], true),
            ("+CFUN", true) => { let f = self.cfun; self.answer(&[format!("+CFUN: {f}")], true) }
            ("+CFUN", false) => match num(&a, 0) {
                Some(f @ (0 | 1 | 4)) => {
                    let was = self.registered();
                    self.cfun = f as u8;
                    self.ok();
                    if was != self.registered() && self.cereg > 0 { let l = self.cereg_line(false); self.urc(&l); }
                }
                _ => self.error(),
            },
            ("+MIPCALL", true) => {
                let l = if reg { format!("+MIPCALL: 1,1,\"{}\"", self.address()) } else { "+MIPCALL: 1,0".to_string() };
                self.answer(&[l], true)
            }
            ("+MLPMCFG", _) | ("+MSSLCFG", _) => self.ok(),
            ("+MREBOOT", _) => { self.ok(); self.reboot(); }
            ("+MHTTPCREATE", false) => self.http_create(a.first().cloned().unwrap_or_default()),
            ("+MHTTPCFG", false) => self.http_cfg(&a),
            ("+MHTTPHEADER", false) => self.http_header(&a),
            ("+MHTTPCONTENT", false) => self.http_content(&a),
            ("+MHTTPREQUEST", false) => self.http_request(&a),
            ("+MHTTPDEL", false) => {
                match num(&a, 0).filter(|&i| i < HTTP_INSTANCES).and_then(|i| self.http[i].take()) {
                    Some(h) => { self.http_drop(h); self.ok() }
                    None => self.error(),
                }
            }
            ("+MIPSTATE", false) => self.mip_state(&a),
            ("+MIPCFG", false) => self.mip_cfg(&a),
            ("+MIPOPEN", false) => self.mip_open(&a),
            ("+MIPSEND", false) => self.mip_send(&a),
            ("+MIPCLOSE", false) => self.mip_close(&a),
            _ => self.error(),
        }
    }

    fn cereg_line(&self, query: bool) -> String {
        let stat = if self.registered() { 1 } else { 0 };
        let tail = if self.cereg >= 2 && stat == 1 { ",\"5A0B\",\"0C3B2D01\",7" } else { "" };
        if query { format!("+CEREG: {},{stat}{tail}", self.cereg) } else { format!("+CEREG: {stat}{tail}") }
    }

    fn reboot(&mut self) {
        let now = self.now_us;
        for h in std::mem::take(&mut self.http).into_iter().flatten() { self.http_drop(h); }
        self.http = (0..HTTP_INSTANCES).map(|_| None).collect();
        for i in 0..SOCKETS { if let Some(s) = self.sockets[i].take() { if let SockState::Connecting(id) | SockState::Connected(id) = s.state { self.stack.close(id, now); } } }
        self.line.clear(); self.data = None; self.cereg = 0; self.cfun = 1;
    }

    // ------------------------------------------------------------------ HTTP
    fn http_create(&mut self, url: String) {
        let Some(i) = self.http.iter().position(Option::is_none) else { self.error(); return };
        let (scheme, rest) = url.split_once("://").unwrap_or(("http", url.as_str()));
        let ssl = scheme.eq_ignore_ascii_case("https");
        let hostport = rest.split('/').next().unwrap_or("");
        let (host, port) = match hostport.rsplit_once(':') {
            Some((h, p)) if p.parse::<u16>().is_ok() => (h.to_string(), p.parse().unwrap()),
            _ => (hostport.to_string(), if ssl { 443 } else { 80 }),
        };
        if host.is_empty() { self.error(); return; }
        self.http[i] = Some(Http { host, port, ssl, hex_in: false, hex_out: false, headers: Vec::new(), content: Vec::new(), method: 1, path: "/".into(),
                                   state: HttpState::Idle, response: Vec::new(), head_done: false, content_length: None, chunked: false, sum: 0 });
        self.answer(&[format!("+MHTTPCREATE: {i}")], true);
    }
    fn http_mut(&mut self, a: &[String], at: usize) -> Option<&mut Http> {
        let i = num(a, at).filter(|&i| i < HTTP_INSTANCES)?;
        self.http[i].as_mut()
    }
    fn http_cfg(&mut self, a: &[String]) {
        let what = a.first().map(|s| s.to_ascii_lowercase()).unwrap_or_default();
        let (x, y) = (num(a, 2), num(a, 3));
        let Some(h) = self.http_mut(a, 1) else { self.error(); return };
        match what.as_str() {
            "ssl" => h.ssl = x == Some(1),
            "encoding" => { h.hex_in = x == Some(1); h.hex_out = y == Some(1); }
            _ => {}
        }
        self.ok();
    }
    fn http_header(&mut self, a: &[String]) {
        let Some(h) = self.http_mut(a, 0) else { self.error(); return };
        if let Some(line) = a.get(3) { if !line.is_empty() { h.headers.push(line.clone()); } }
        self.ok();
    }
    fn http_content(&mut self, a: &[String]) {
        let Some(i) = num(a, 0).filter(|&i| i < HTTP_INSTANCES && self.http[i].is_some()) else { self.error(); return };
        let len = num(a, 2).unwrap_or(0);
        if let Some(inline) = a.get(3) {
            let h = self.http[i].as_mut().unwrap();
            let data = if h.hex_in { unhex(inline) } else { inline.as_bytes().to_vec() };
            h.content.extend(data);
            self.ok();
        } else if len == 0 {
            self.ok();
        } else {
            self.data = Some((DataFor::HttpContent(i), len, Vec::new()));
            let at = self.now_us + ANSWER_US;
            self.send(at, "\r\n>");
        }
    }
    fn http_request(&mut self, a: &[String]) {
        let Some(i) = num(a, 0).filter(|&i| i < HTTP_INSTANCES && self.http[i].is_some()) else { self.error(); return };
        let method = num(a, 1).unwrap_or(1) as u8;
        let raw = a.get(3).cloned().unwrap_or_else(|| "/".into());
        let now = self.now_us;
        let h = self.http[i].as_mut().unwrap();
        h.path = if h.hex_in { String::from_utf8_lossy(&unhex(&raw)).into_owned() } else { raw };
        if !h.path.starts_with('/') { h.path.insert(0, '/'); }
        h.method = method;
        h.response.clear(); h.head_done = false; h.content_length = None; h.chunked = false; h.sum = 0;
        let host = h.host.clone();
        self.http_requests += 1;
        self.ok();
        let q = self.stack.resolve(&host, now);
        self.http[i].as_mut().unwrap().state = HttpState::Resolving(q);
    }
    fn http_drop(&mut self, h: Http) {
        if let HttpState::Connecting(id) | HttpState::Waiting(id) = h.state { let now = self.now_us; self.stack.close(id, now); }
    }
    /// The request on instance `i` failed: its connection goes, the instance stays (the
    /// driver deletes it).
    fn http_fail(&mut self, i: usize, code: u8) {
        if let Some(h) = self.http[i].as_mut() {
            let state = std::mem::replace(&mut h.state, HttpState::Done);
            if let HttpState::Connecting(id) | HttpState::Waiting(id) = state { let now = self.now_us; self.stack.close(id, now); }
        }
        self.urc(&format!("+MHTTPURC: \"err\",{i},{code}"));
    }
    fn http_request_bytes(h: &Http) -> Vec<u8> {
        const METHODS: [&str; 6] = ["GET", "GET", "POST", "PUT", "DELETE", "HEAD"];
        let mut r = format!("{} {} HTTP/1.1\r\nHost: {}\r\n", METHODS.get(h.method as usize).unwrap_or(&"GET"), h.path, h.host);
        for l in &h.headers { r.push_str(l); r.push_str("\r\n"); }
        if !h.content.is_empty() || matches!(h.method, 2 | 3) { r.push_str(&format!("Content-Length: {}\r\n", h.content.len())); }
        r.push_str("\r\n");
        let mut b = r.into_bytes();
        b.extend_from_slice(&h.content);
        b
    }
    /// Bytes of the response to instance `i`; `closed` when the server closed the connection.
    fn http_data(&mut self, i: usize, data: &[u8], closed: bool) {
        let Some(h) = self.http[i].as_mut() else { return };
        h.response.extend_from_slice(data);
        let mut urcs = Vec::new();
        if !h.head_done {
            let Some(end) = h.response.windows(4).position(|w| w == b"\r\n\r\n") else {
                if closed { self.http_fail(i, 5); }
                return;
            };
            let head = String::from_utf8_lossy(&h.response[..end]).into_owned();
            h.response.drain(..end + 4);
            h.head_done = true;
            let mut lines = head.split("\r\n");
            let code: u16 = lines.next().and_then(|s| s.split_whitespace().nth(1)).and_then(|c| c.parse().ok()).unwrap_or(0);
            let fields: Vec<&str> = lines.collect();
            for f in &fields {
                if let Some((k, v)) = f.split_once(':') {
                    if k.trim().eq_ignore_ascii_case("content-length") { h.content_length = v.trim().parse().ok(); }
                    if k.trim().eq_ignore_ascii_case("transfer-encoding") && v.to_ascii_lowercase().contains("chunked") { h.chunked = true; }
                }
            }
            if h.method == 5 || code == 204 || code == 304 { h.content_length = Some(0); h.chunked = false; }
            let block = fields.iter().map(|f| format!("{f}\r\n")).collect::<String>();
            let shown = if h.hex_out { hex(block.as_bytes()) } else { block.clone() };
            urcs.push(format!("+MHTTPURC: \"header\",{i},{code},{},{shown}", block.len()));
        }
        // the body: whole pieces as they come; a close-delimited one at the end
        let mut done = false;
        let mut pieces: Vec<Vec<u8>> = Vec::new();
        if h.chunked {
            loop {
                let Some(eol) = h.response.windows(2).position(|w| w == b"\r\n") else { break };
                let size = usize::from_str_radix(String::from_utf8_lossy(&h.response[..eol]).split(';').next().unwrap_or("").trim(), 16).unwrap_or(0);
                if size == 0 { done = true; h.response.clear(); break; }
                // a chunk size from the network that no buffer could hold ends the body (RFC 9112
                // 7.1: recipients must anticipate large numerals and prevent overflows)
                let Some(need) = size.checked_add(eol + 4).filter(|&n| n <= MAX_CHUNK) else { done = true; h.response.clear(); break };
                if h.response.len() < need { break; }
                pieces.push(h.response[eol + 2..eol + 2 + size].to_vec());
                h.response.drain(..eol + 2 + size + 2);
            }
            if closed { done = true; }
        } else if let Some(total) = h.content_length {
            let take = h.response.len().min(total - h.sum);
            if take > 0 { pieces.push(h.response.drain(..take).collect()); }
            done = h.sum + take >= total;
            if closed && !done { done = true; }
        } else if closed {
            pieces.push(std::mem::take(&mut h.response));
            h.content_length = Some(pieces[0].len());
            done = true;
        }
        let total = if h.chunked { 0 } else { h.content_length.unwrap_or(0) };
        for p in pieces {
            for c in p.chunks(CONTENT_PIECE) {
                h.sum += c.len();
                let shown = if h.hex_out { hex(c) } else { String::from_utf8_lossy(c).into_owned() };
                urcs.push(format!("+MHTTPURC: \"content\",{i},{total},{},{},{shown}", h.sum, c.len()));
            }
        }
        if done && (h.chunked || h.sum == 0) { urcs.push(format!("+MHTTPURC: \"content\",{i},{total},{},0", h.sum)); }
        if done {
            if let HttpState::Waiting(id) | HttpState::Connecting(id) = h.state { let now = self.now_us; self.stack.close(id, now); }
            if let Some(h) = self.http[i].as_mut() { h.state = HttpState::Done; }
        }
        for u in urcs { self.urc(&u); }
    }

    // ------------------------------------------------------------------ TCP sockets
    fn sock_index(a: &[String]) -> Option<usize> { num(a, 0).filter(|&i| i < SOCKETS) }
    fn mip_state(&mut self, a: &[String]) {
        let Some(i) = Self::sock_index(a) else { self.error(); return };
        let line = match &self.sockets[i] {
            Some(s) => format!("+MIPSTATE: {i},\"TCP\",\"{}\",{},\"{}\"", s.host, s.port, match s.state { SockState::Connected(_) => "CONNECTED", SockState::Initial => "INITIAL", _ => "CONNECTING" }),
            None => format!("+MIPSTATE: {i},,,,\"INITIAL\""),
        };
        self.answer(&[line], true);
    }
    fn mip_cfg(&mut self, a: &[String]) {
        let what = a.first().map(|s| s.to_ascii_lowercase()).unwrap_or_default();
        let Some(i) = num(a, 1).filter(|&i| i < SOCKETS) else { self.ok(); return };
        let s = self.sockets[i].get_or_insert_with(|| Sock { host: String::new(), port: 0, ssl: false, hex: false, state: SockState::Initial });
        match what.as_str() { "ssl" => s.ssl = num(a, 2) == Some(1), "encoding" => s.hex = num(a, 2) == Some(1), _ => {} }
        self.ok();
    }
    fn mip_open(&mut self, a: &[String]) {
        let Some(i) = Self::sock_index(a) else { self.error(); return };
        if !a.get(1).is_some_and(|p| p.eq_ignore_ascii_case("TCP")) || !self.registered() { self.error(); return; }
        if matches!(self.sockets[i].as_ref().map(|s| s.state), Some(SockState::Connecting(_) | SockState::Connected(_) | SockState::Resolving(_))) { self.error(); return; }
        let (host, port) = (a.get(2).cloned().unwrap_or_default(), num(a, 3).unwrap_or(0) as u16);
        let now = self.now_us;
        self.ok();
        let q = self.stack.resolve(&host, now);
        let s = self.sockets[i].get_or_insert_with(|| Sock { host: String::new(), port: 0, ssl: false, hex: false, state: SockState::Initial });
        s.host = host; s.port = port; s.state = SockState::Resolving(q);
    }
    fn mip_send(&mut self, a: &[String]) {
        let Some(i) = Self::sock_index(a) else { self.error(); return };
        let Some(SockState::Connected(id)) = self.sockets[i].as_ref().map(|s| s.state) else { self.error(); return };
        let len = num(a, 1).unwrap_or(0);
        let raw = a.get(2).cloned().unwrap_or_default();
        let data = if self.sockets[i].as_ref().unwrap().hex { unhex(&raw) } else { raw.into_bytes() };
        let data = &data[..len.min(data.len())];
        let now = self.now_us;
        self.stack.send(id, data, now);
        self.ok();
        self.urc(&format!("+MIPSEND: {i},{}", data.len()));
    }
    fn mip_close(&mut self, a: &[String]) {
        let Some(i) = Self::sock_index(a) else { self.error(); return };
        let now = self.now_us;
        match self.sockets[i].take() {
            Some(s) => {
                if let SockState::Connecting(id) | SockState::Connected(id) = s.state { self.stack.close(id, now); }
                self.ok();
                self.urc(&format!("+MIPCLOSE: {i}"));
            }
            None => self.error(),
        }
    }

    // ------------------------------------------------------------------ the network
    fn network_events(&mut self, now_us: u64) {
        for e in self.stack.poll(now_us) {
            match e {
                Event::Resolved { query, addr } => {
                    if let Some(i) = self.http.iter().position(|h| h.as_ref().is_some_and(|h| h.state == HttpState::Resolving(query))) {
                        match addr {
                            Some(ip) => { let port = self.http[i].as_ref().unwrap().port; let id = self.stack.connect(ip, port, now_us); self.http[i].as_mut().unwrap().state = HttpState::Connecting(id); }
                            None => self.http_fail(i, 1),
                        }
                    } else if let Some(i) = self.sockets.iter().position(|s| s.as_ref().is_some_and(|s| s.state == SockState::Resolving(query))) {
                        match addr {
                            Some(ip) => { let port = self.sockets[i].as_ref().unwrap().port; let id = self.stack.connect(ip, port, now_us); self.sockets[i].as_mut().unwrap().state = SockState::Connecting(id); }
                            None => { self.sockets[i].as_mut().unwrap().state = SockState::Initial; self.urc(&format!("+MIPOPEN: {i},2")); }
                        }
                    }
                }
                Event::Connected(id) => {
                    if let Some(i) = self.http_by_sock(id) {
                        if self.http[i].as_ref().unwrap().ssl { self.http_fail(i, 4); continue; }
                        let req = Self::http_request_bytes(self.http[i].as_ref().unwrap());
                        self.http[i].as_mut().unwrap().state = HttpState::Waiting(id);
                        self.stack.send(id, &req, now_us);
                    } else if let Some(i) = self.sock_by_id(id) {
                        if self.sockets[i].as_ref().unwrap().ssl {
                            self.stack.close(id, now_us);
                            self.sockets[i].as_mut().unwrap().state = SockState::Initial;
                            self.urc(&format!("+MIPOPEN: {i},2"));
                            continue;
                        }
                        self.sockets[i].as_mut().unwrap().state = SockState::Connected(id);
                        self.urc(&format!("+MIPOPEN: {i},0"));
                    }
                }
                Event::Refused(id) => {
                    if let Some(i) = self.http_by_sock(id) { self.http_fail(i, 2); }
                    else if let Some(i) = self.sock_by_id(id) { self.sockets[i].as_mut().unwrap().state = SockState::Initial; self.urc(&format!("+MIPOPEN: {i},2")); }
                }
                Event::Data(id, d) => {
                    if let Some(i) = self.http_by_sock(id) { self.http_data(i, &d, false); }
                    else if let Some(i) = self.sock_by_id(id) {
                        let hexed = self.sockets[i].as_ref().unwrap().hex;
                        for c in d.chunks(CONTENT_PIECE) {
                            let shown = if hexed { hex(c) } else { String::from_utf8_lossy(c).into_owned() };
                            self.urc(&format!("+MIPURC: \"rtcp\",{i},{},{shown}", c.len()));
                        }
                    }
                }
                Event::Closed(id) => {
                    if let Some(i) = self.http_by_sock(id) { self.http_data(i, &[], true); }
                    else if let Some(i) = self.sock_by_id(id) {
                        self.stack.close(id, now_us);
                        self.sockets[i].as_mut().unwrap().state = SockState::Initial;
                        self.urc(&format!("+MIPURC: \"disconn\",{i},1"));
                    }
                }
                Event::Datagram(..) => {}
            }
        }
    }
    fn http_by_sock(&self, id: SocketId) -> Option<usize> {
        self.http.iter().position(|h| h.as_ref().is_some_and(|h| matches!(h.state, HttpState::Connecting(s) | HttpState::Waiting(s) if s == id)))
    }
    fn sock_by_id(&self, id: SocketId) -> Option<usize> {
        self.sockets.iter().position(|s| s.as_ref().is_some_and(|s| matches!(s.state, SockState::Connecting(x) | SockState::Connected(x) if x == id)))
    }
}

impl UartPart for Ml307 {
    fn receive(&mut self, byte: u8, baud: Option<u32>, now_us: u64) {
        self.now_us = now_us;
        if !self.powered { return; }
        // a byte at another rate is a framing error: dropped
        let Some(b) = baud else { return };
        if b.abs_diff(self.baud) as u64 * 100 > self.baud as u64 * 3 { return; }
        if std::mem::take(&mut self.after_cr) && byte == b'\n' { return; }
        if let Some((what, len, mut got)) = self.data.take() {
            got.push(byte);
            if got.len() < len { self.data = Some((what, len, got)); return; }
            match what {
                DataFor::HttpContent(i) => {
                    if let Some(h) = self.http[i].as_mut() { h.content.extend(got); self.ok(); } else { self.error(); }
                }
            }
            return;
        }
        match byte {
            b'\r' => {
                self.after_cr = true;
                let line = String::from_utf8_lossy(&std::mem::take(&mut self.line)).into_owned();
                // whatever came before the command (noise, a half line) is not part of it
                if let Some(start) = line.to_ascii_uppercase().find("AT") { self.command(&line[start..]); }
            }
            b'\n' => {}
            _ => { if self.line.len() < 16384 { self.line.push(byte); } }
        }
    }
    fn transmit(&mut self, now_us: u64) -> Option<(u32, Vec<u8>)> {
        self.now_us = now_us;
        if self.powered && now_us >= self.last_poll_us + POLL_US {
            self.last_poll_us = now_us;
            self.network_events(now_us);
        }
        self.tx.due(now_us)
    }
    fn set_powered(&mut self, on: bool, now_us: u64) {
        if on == self.powered { return; }
        self.now_us = now_us;
        self.powered = on;
        self.reboot();
        self.tx.clear();
        self.baud = POWER_ON_BAUD;
    }
    fn network(&mut self) -> Option<&mut VirtualNet> { Some(&mut self.stack.net) }
    fn set_debug(&mut self, on: bool) { self.debug = on; }
    fn summary(&self) -> String {
        let n = &self.stack.net;
        format!("ML307R: {} AT commands, {} HTTP requests, at {} baud{}; its network: {} DNS answers, {} TCP refused", self.commands, self.http_requests, self.baud,
                if self.powered { "" } else { ", off" }, n.dns_answers, n.tcp_rejects)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Type `cmd` at the module's rate and collect what it answers within `ms`.
    fn at(m: &mut Ml307, t: &mut u64, cmd: &str, ms: u64) -> String {
        let baud = m.baud();
        for b in cmd.bytes().chain(*b"\r\n") { *t += 10; m.receive(b, Some(baud), *t); }
        let mut out = Vec::new();
        for _ in 0..ms { *t += 1000; if let Some((_, d)) = m.transmit(*t) { out.extend(d); } }
        String::from_utf8_lossy(&out).into_owned()
    }

    #[test]
    fn identifies_and_registers_as_the_driver_expects() {
        let mut m = Ml307::new();
        let mut t = 0;
        assert_eq!(at(&mut m, &mut t, "AT", 5), "\r\nOK\r\n");
        assert_eq!(at(&mut m, &mut t, "AT+IPR=921600", 5), "\r\nOK\r\n");
        assert_eq!(m.baud(), 921_600);
        assert_eq!(at(&mut m, &mut t, "AT+CGMR", 5), "\r\nML307R-DL-MBRH0S00\r\n\r\nOK\r\n");
        assert!(at(&mut m, &mut t, "AT+CPIN?", 5).contains("+CPIN: READY"));
        assert_eq!(at(&mut m, &mut t, "AT+CEREG=2", 5), "\r\nOK\r\n");
        assert!(at(&mut m, &mut t, "AT+CEREG?", 5).starts_with("\r\n+CEREG: 2,1,"));
        assert!(at(&mut m, &mut t, "AT+MIPCALL?", 5).contains("+MIPCALL: 1,1,\"10.0.2.15\""));
        assert!(at(&mut m, &mut t, "AT+CSQ", 5).contains("+CSQ: 25,99"));
        assert!(at(&mut m, &mut t, "AT+FOO", 5).contains("ERROR"));
    }

    #[test]
    fn bytes_at_another_rate_are_not_heard() {
        let mut m = Ml307::new();
        let mut t = 0;
        for b in *b"AT\r\n" { t += 10; m.receive(b, Some(921_600), t); }
        assert!(m.transmit(t + 10_000).is_none());
    }

    #[test]
    fn https_on_a_closed_network_fails_to_connect() {
        let mut m = Ml307::new();
        let mut t = 0;
        assert!(at(&mut m, &mut t, "AT+MHTTPCREATE=\"https://api.tenclass.net\"", 5).contains("+MHTTPCREATE: 0"));
        at(&mut m, &mut t, "AT+MHTTPCFG=\"encoding\",0,1,1", 5);
        let r = at(&mut m, &mut t, &format!("AT+MHTTPREQUEST=0,1,0,{}", hex(b"/xiaozhi/ota/")), 20);
        assert!(r.contains("+MHTTPURC: \"err\",0,2"), "{r:?}");
    }

    #[test]
    fn http_get_from_the_world_endpoint() {
        let mut m = Ml307::new();
        let mut t = 0;
        assert!(at(&mut m, &mut t, "AT+MHTTPCREATE=\"http://10.0.2.103\"", 5).contains("+MHTTPCREATE: 0"));
        at(&mut m, &mut t, "AT+MHTTPCFG=\"encoding\",0,1,1", 5);
        let r = at(&mut m, &mut t, &format!("AT+MHTTPREQUEST=0,1,0,{}", hex(b"/3000")), 1000);
        assert!(r.contains("+MHTTPURC: \"header\",0,200,"), "{r:.200}");
        let mut body = Vec::new();
        for l in r.split("\r\n").filter(|l| l.starts_with("+MHTTPURC: \"content\"")) {
            let a = args(l.trim_start_matches("+MHTTPURC: "));
            assert_eq!(a[2], "3000");
            body.extend(unhex(&a[5]));
        }
        assert_eq!(body.len(), 3000);
        assert_eq!(body[1000], (1000 % 256) as u8);
        assert!(at(&mut m, &mut t, "AT+MHTTPDEL=0", 5).contains("OK"));
    }

    #[test]
    fn a_chunk_size_beyond_any_buffer_ends_the_body() {
        let mut m = Ml307::new();
        let mut t = 0;
        at(&mut m, &mut t, "AT+MHTTPCREATE=\"http://10.0.2.103\"", 5);
        // once `eol + 2 + size + 2` overflowed before the slice
        m.http_data(0, b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\nffffffffffffffff\r\nxyz", false);
        assert!(matches!(m.http[0].as_ref().unwrap().state, HttpState::Done));
        m.http_data(0, b"more", true);
    }

    #[test]
    fn content_after_the_prompt() {
        let mut m = Ml307::new();
        let mut t = 0;
        at(&mut m, &mut t, "AT+MHTTPCREATE=\"http://10.0.2.103\"", 5);
        assert_eq!(at(&mut m, &mut t, "AT+MHTTPCONTENT=0,0,4", 5), "\r\n>");
        for b in *b"abcd" { t += 10; m.receive(b, Some(115_200), t); }
        let mut out = Vec::new();
        for _ in 0..5 { t += 1000; if let Some((_, d)) = m.transmit(t) { out.extend(d); } }
        assert_eq!(out, b"\r\nOK\r\n");
        assert_eq!(m.http[0].as_ref().unwrap().content, b"abcd");
    }

    #[test]
    fn tcp_echo_through_the_module() {
        let mut m = Ml307::new();
        let mut t = 0;
        assert!(at(&mut m, &mut t, "AT+MIPSTATE=0", 5).contains("\"INITIAL\""));
        at(&mut m, &mut t, "AT+MIPCFG=\"encoding\",0,1,1", 5);
        let r = at(&mut m, &mut t, "AT+MIPOPEN=0,\"TCP\",\"10.0.2.102\",7,,0", 20);
        assert!(r.contains("+MIPOPEN: 0,0"), "{r:?}");
        let r = at(&mut m, &mut t, &format!("AT+MIPSEND=0,5,{}", hex(b"hello")), 20);
        assert!(r.contains("+MIPSEND: 0,5") && r.contains(&format!("+MIPURC: \"rtcp\",0,5,{}", hex(b"hello"))), "{r:?}");
        assert!(at(&mut m, &mut t, "AT+MIPCLOSE=0", 5).contains("+MIPCLOSE: 0"));
    }
}
