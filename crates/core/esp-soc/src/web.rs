//! Minimal HTTP + WebSocket (RFC 6455) server for the board UI — no external crates.
//! Text frames carry JSON; binary frames carry TFT frames (type 1) and audio (type 2).
use crate::hostport::{HostPort, PortEvent};
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// One connected browser: frames are queued and written by a dedicated thread so a slow or
/// frozen tab can never block the emulator. When the queue is full, new frames are dropped.
pub struct Client { tx: std::sync::mpsc::SyncSender<Vec<u8>>, pub peer: Option<std::net::SocketAddr> }
impl Client {
    fn send(&self, f: Vec<u8>) -> bool {
        match self.tx.try_send(f) {
            Ok(()) => true,
            Err(std::sync::mpsc::TrySendError::Full(_)) => true,          // drop this frame, keep the client
            Err(std::sync::mpsc::TrySendError::Disconnected(_)) => false, // writer thread gone: client closed
        }
    }
}

pub struct Shared {
    /// queue mode (the wasm build): messages go to `outbox` for the JS glue instead of to sockets
    pub queue: bool,
    pub outbox: VecDeque<(u8, Vec<u8>)>,
    pub clients: Vec<Client>,
    /// text messages from pages and the API; an API message carries where its outcome goes
    pub incoming: VecDeque<(String, Option<Reply>)>,
    pub incoming_bin: VecDeque<Vec<u8>>,
    pub web_dir: String,
    pub hello: Vec<Vec<u8>>,     // frames sent to every new client (board description etc.)
    /// files served from memory when `web_dir` is empty or does not have them: (path, bytes)
    pub assets: &'static [(&'static str, &'static [u8])],
    /// accept pages from other hosts (the listener is not on loopback): same-origin only
    pub allow_remote: bool,
    /// host names, besides `localhost` and IP addresses, that requests may be addressed to
    /// (`--allow-host`): the defence against DNS rebinding
    pub allowed_hosts: Vec<String>,
    /// the latest state message, for `GET /api/state`
    pub state: String,
    /// what the machine is (the hello message), for `GET /api/device`
    pub info: String,
    /// the latest display message (type 1), for `GET /api/screenshot.bmp`
    pub frame: Vec<u8>,
    /// the host speaker's stream (`audio::Timeline`): rate, channels and its last
    /// `SPEAKER_SECONDS`, for `GET /api/speaker.wav`
    pub speaker: Option<(u32, u8, VecDeque<i16>)>,
    /// the board's USB serial ports (`GET /api/serial`): the connector's id, the host's end
    pub ports: Vec<(String, HostPort)>,
}

/// The seconds of the host speaker's stream `GET /api/speaker.wav` serves.
pub const SPEAKER_SECONDS: u32 = 10;

/// Where the outcome of a message sent through `POST /api/command` goes: `Ok` once the machine
/// applied it, or why it did not.
pub type Reply = std::sync::mpsc::SyncSender<Result<(), String>>;

/// How long `POST /api/command` waits for the machine to apply a message before it answers that
/// the message is queued (wall time: a machine busy elsewhere polls its input later).
const REPLY_WAIT: Duration = Duration::from_secs(5);

/// How long a client may keep the thread that serves its HTTP request without getting on: to send
/// the request's head, to send more of its body, to take more of the answer. A WebSocket has no
/// such limit: it is silent for as long as nothing happens.
const PATIENCE: Duration = Duration::from_secs(30);

/// The most connections served at a time; one more is answered 503. Each has one thread, a
/// WebSocket two. (A page has one WebSocket, and a browser opens about six connections besides.)
const MAX_CONNECTIONS: usize = 64;

/// The HTTP API: method and path of every endpoint (`api/openapi.yaml` describes each; a test
/// holds the two together). `/api/openapi.yaml` is served from the embedded assets.
pub const ROUTES: &[(&str, &str)] = &[
    ("GET", "/api/state"), ("GET", "/api/device"), ("GET", "/api/screenshot.bmp"), ("GET", "/api/speaker.wav"), ("GET", "/api/openapi.yaml"), ("GET", "/api/serial"),
    ("POST", "/api/command"), ("POST", "/api/firmware"), ("POST", "/api/camera"), ("POST", "/api/sd"),
];

/// Pages served when nothing else is configured: none.
const NO_ASSETS: &[(&str, &[u8])] = &[];

#[derive(Clone)]
pub struct WebServer { pub shared: Arc<Mutex<Shared>>, pub port: u16 }

fn sha1(msg: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let mut m = msg.to_vec();
    m.push(0x80);
    while m.len() % 64 != 56 { m.push(0); }
    m.extend_from_slice(&((msg.len() as u64) * 8).to_be_bytes());
    for chunk in m.chunks(64) {
        let mut w = [0u32; 80];
        for (i, word) in w[..16].iter_mut().enumerate() { *word = u32::from_be_bytes([chunk[4 * i], chunk[4 * i + 1], chunk[4 * i + 2], chunk[4 * i + 3]]); }
        for i in 16..80 { w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1); }
        let (mut a, mut b, mut c, mut d, mut e) = (h[0], h[1], h[2], h[3], h[4]);
        for (i, &word) in w.iter().enumerate() {
            let (f, k) = match i { 0..=19 => ((b & c) | (!b & d), 0x5A827999), 20..=39 => (b ^ c ^ d, 0x6ED9EBA1), 40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC), _ => (b ^ c ^ d, 0xCA62C1D6) };
            let t = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(word);
            e = d; d = c; c = b.rotate_left(30); b = a; a = t;
        }
        h[0] = h[0].wrapping_add(a); h[1] = h[1].wrapping_add(b); h[2] = h[2].wrapping_add(c); h[3] = h[3].wrapping_add(d); h[4] = h[4].wrapping_add(e);
    }
    let mut out = [0u8; 20];
    for i in 0..5 { out[4 * i..4 * i + 4].copy_from_slice(&h[i].to_be_bytes()); }
    out
}

fn b64(d: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut o = String::new();
    for c in d.chunks(3) {
        let v = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        o.push(T[(v >> 18 & 63) as usize] as char); o.push(T[(v >> 12 & 63) as usize] as char);
        o.push(if c.len() > 1 { T[(v >> 6 & 63) as usize] as char } else { '=' }); o.push(if c.len() > 2 { T[(v & 63) as usize] as char } else { '=' });
    }
    o
}

pub(crate) fn frame(opcode: u8, data: &[u8]) -> Vec<u8> {
    let mut f = vec![0x80 | opcode];
    let n = data.len();
    if n < 126 { f.push(n as u8); } else if n < 65536 { f.push(126); f.extend_from_slice(&(n as u16).to_be_bytes()); } else { f.push(127); f.extend_from_slice(&(n as u64).to_be_bytes()); }
    f.extend_from_slice(data);
    f
}

impl WebServer {
    pub fn start(port: u16, web_dir: String) -> std::io::Result<WebServer> { Self::start_on("127.0.0.1", port, web_dir, NO_ASSETS) }
    /// Listen on `addr`:`port`. Files come from `web_dir` when it is set and has them, from
    /// `assets` otherwise. A listener that is not on loopback accepts pages from other hosts,
    /// as long as they were served by this server.
    pub fn start_on(addr: &str, port: u16, web_dir: String, assets: &'static [(&'static str, &'static [u8])]) -> std::io::Result<WebServer> {
        let listener = TcpListener::bind((addr, port))?;
        let port = listener.local_addr()?.port();
        let allow_remote = !listener.local_addr()?.ip().is_loopback();
        let shared = Arc::new(Mutex::new(Shared { queue: false, outbox: VecDeque::new(), clients: Vec::new(), incoming: VecDeque::new(), incoming_bin: VecDeque::new(), web_dir, hello: Vec::new(),
                                                  assets, allow_remote, allowed_hosts: Vec::new(), state: String::new(), info: String::new(), frame: Vec::new(), speaker: None, ports: Vec::new() }));
        let s2 = shared.clone();
        std::thread::spawn(move || serve(listener, s2, PATIENCE, MAX_CONNECTIONS));
        Ok(WebServer { shared, port })
    }
    /// A server with no sockets: everything sent is queued for whoever drains `take_outbox`
    /// (the wasm glue), and input arrives through `push_incoming*`. Same protocol, no transport.
    pub fn queued() -> WebServer {
        WebServer { shared: Arc::new(Mutex::new(Shared { queue: true, outbox: VecDeque::new(), clients: Vec::new(), incoming: VecDeque::new(), incoming_bin: VecDeque::new(), web_dir: String::new(), hello: Vec::new(),
                                                         assets: NO_ASSETS, allow_remote: false, allowed_hosts: Vec::new(), state: String::new(), info: String::new(), frame: Vec::new(), speaker: None, ports: Vec::new() })), port: 0 }
    }
    pub fn send_text(&self, s: &str) { self.emit(1, s.as_bytes()); }
    pub fn send_binary(&self, d: &[u8]) { self.emit(2, d); }
    fn emit(&self, kind: u8, d: &[u8]) {
        let mut sh = self.shared.lock().unwrap();
        if sh.queue {
            sh.outbox.push_back((kind, d.to_vec()));
        } else {
            let f = frame(kind, d);
            sh.clients.retain(|c| c.send(f.clone()));
        }
    }
    /// Queue mode: take everything sent since the last call, as (1 = text, 2 = binary) messages.
    pub fn take_outbox(&self) -> Vec<(u8, Vec<u8>)> { self.shared.lock().unwrap().outbox.drain(..).collect() }
    pub fn push_incoming(&self, s: String) { self.shared.lock().unwrap().incoming.push_back((s, None)); }
    pub fn push_incoming_bin(&self, d: Vec<u8>) { queue_binary(&mut self.shared.lock().unwrap(), d); }
    pub fn set_hello(&self, frames: Vec<Vec<u8>>) { self.shared.lock().unwrap().hello = frames; }
    pub fn set_state(&self, state: String) { self.shared.lock().unwrap().state = state; }
    pub fn set_info(&self, info: String) { let mut sh = self.shared.lock().unwrap(); if sh.info != info { sh.info = info; } }
    pub fn set_ports(&self, ports: Vec<(String, HostPort)>) { self.shared.lock().unwrap().ports = ports; }
    pub fn set_frame(&self, frame: Vec<u8>) { self.shared.lock().unwrap().frame = frame; }
    /// More of the host speaker's stream: `silence` frames, then `samples` (interleaved), all at
    /// `rate` with `channels` a frame. Only the last `SPEAKER_SECONDS` are kept.
    pub fn push_speaker(&self, rate: u32, channels: u8, silence: u64, samples: &[i16]) {
        let mut sh = self.shared.lock().unwrap();
        let keep = (rate * SPEAKER_SECONDS) as usize * channels.max(1) as usize;
        if sh.speaker.as_ref().is_none_or(|(r, c, _)| (*r, *c) != (rate, channels)) { sh.speaker = Some((rate, channels, VecDeque::new())); }
        let ring = &mut sh.speaker.as_mut().unwrap().2;
        let zeros = (silence as usize).saturating_mul(channels.max(1) as usize).min(keep);
        ring.extend(std::iter::repeat_n(0, zeros));
        ring.extend(samples.iter().copied());
        if ring.len() > keep { let n = ring.len() - keep; ring.drain(..n); }
    }
    /// Only socket clients replay a late-join snapshot; queued consumers use the live outbox.
    pub fn needs_hello(&self) -> bool { !self.shared.lock().unwrap().queue }
    pub fn poll_incoming(&self) -> Vec<String> { self.poll_incoming_replies().into_iter().map(|(m, _)| m).collect() }
    /// The messages that arrived, each with where its outcome goes when it came through the API.
    pub fn poll_incoming_replies(&self) -> Vec<(String, Option<Reply>)> { let mut sh = self.shared.lock().unwrap(); sh.incoming.drain(..).collect() }
    /// Host names requests may be addressed to besides `localhost` and IP addresses.
    pub fn allow_hosts(&self, hosts: &[String]) {
        self.shared.lock().unwrap().allowed_hosts = hosts.iter().map(|h| h.trim().trim_end_matches('.').to_ascii_lowercase()).filter(|h| !h.is_empty()).collect();
    }
    pub fn poll_incoming_bin(&self) -> Vec<Vec<u8>> { let mut sh = self.shared.lock().unwrap(); sh.incoming_bin.drain(..).collect() }
    pub fn clients(&self) -> usize { self.shared.lock().unwrap().clients.len() }
}

/// Queue a binary message from a page. Microphone audio (type 3) is a stream: it is bounded
/// and the oldest chunk goes when the machine is not keeping up. Uploads are never dropped
/// while there is room for a handful of them; false when there is not.
fn queue_binary(sh: &mut Shared, d: Vec<u8>) -> bool {
    if d.first() == Some(&3) {
        while sh.incoming_bin.iter().filter(|m| m.first() == Some(&3)).count() >= 32 {
            let Some(i) = sh.incoming_bin.iter().position(|m| m.first() == Some(&3)) else { break };
            sh.incoming_bin.remove(i);
        }
    } else if sh.incoming_bin.iter().filter(|m| m.first() != Some(&3)).count() >= 8 { return false; }
    sh.incoming_bin.push_back(d);
    true
}

/// Whether a request is addressed to this server by a name no one else controls. A page that
/// DNS rebinding moved onto this server's address still addresses its requests to its own
/// domain, and as far as its browser knows it is same-origin with them, so the Origin check
/// alone lets it through. Accepted: an IPv4 or IPv6 literal (rebinding needs a name), the name
/// `localhost` (it always resolves to loopback: RFC 6761, section 6.3), and the names the user
/// allows (`--allow-host`). One Host field with a valid value is required (RFC 9112, section 3.2:
/// a request without one, with two, or with an invalid value is answered 400).
fn host_check(head: &str, allowed: &[String]) -> Result<(), (&'static str, &'static str)> {
    const BAD: (&str, &str) = ("400 Bad Request", "one valid Host header is required");
    let mut hosts = head.lines().skip(1).take_while(|l| !l.is_empty())
        .filter_map(|l| l.split_once(':').filter(|(n, _)| n.trim().eq_ignore_ascii_case("Host")).map(|(_, v)| v.trim()));
    let (Some(host), None) = (hosts.next(), hosts.next()) else { return Err(BAD) };
    let port_ok = |p: &str| p.is_empty() || (p.len() <= 5 && p.bytes().all(|b| b.is_ascii_digit()) && p.parse::<u16>().is_ok());
    if let Some(rest) = host.strip_prefix('[') {
        // an IP-literal (RFC 3986, section 3.2.2): only IPv6 here
        let (ip, port) = rest.split_once(']').ok_or(BAD)?;
        if ip.parse::<std::net::Ipv6Addr>().is_err() || !port.strip_prefix(':').map_or(port.is_empty(), port_ok) { return Err(BAD) }
        return Ok(());
    }
    let (name, port) = host.rsplit_once(':').unwrap_or((host, ""));
    if !port_ok(port) || name.is_empty() { return Err(BAD) }
    if !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.' || b == b'_') { return Err(BAD) }
    if name.parse::<std::net::Ipv4Addr>().is_ok() { return Ok(()) }
    let name = name.trim_end_matches('.').to_ascii_lowercase();
    if name == "localhost" || allowed.iter().any(|a| *a == name) { return Ok(()) }
    Err(("403 Forbidden", "this server is not known by that name: address it as localhost or by IP address, or start m5emu with --allow-host NAME"))
}

/// A page from another host may connect when it was served by this server: its Origin names
/// the same host and port the request was addressed to.
fn same_origin(head: &str) -> bool {
    let Some(origin) = header(head, "Origin") else { return true; };
    let Some(host) = header(head, "Host") else { return false; };
    origin.strip_prefix("http://").or_else(|| origin.strip_prefix("https://")) == Some(host)
}

/// The display message `[1][w][h][RGB565...]` as a 24-bit BMP.
fn bmp_from_frame(frame: &[u8]) -> Option<Vec<u8>> {
    if frame.len() < 5 || frame[0] != 1 { return None; }
    let (w, h) = (u16::from_le_bytes([frame[1], frame[2]]) as usize, u16::from_le_bytes([frame[3], frame[4]]) as usize);
    let px = frame.get(5..5 + w * h * 2)?;
    let row = (w * 3 + 3) & !3;
    let mut out = Vec::with_capacity(54 + row * h);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&((54 + row * h) as u32).to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(w as i32).to_le_bytes());
    out.extend_from_slice(&(-(h as i32)).to_le_bytes());          // top-down
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(&[0; 24]);
    for y in 0..h {
        for x in 0..w {
            let p = u16::from_le_bytes([px[(y * w + x) * 2], px[(y * w + x) * 2 + 1]]);
            let (r, g, b) = ((p >> 11) as u8, (p >> 5) as u8 & 0x3f, p as u8 & 0x1f);
            out.extend_from_slice(&[(b << 3) | (b >> 2), (g << 2) | (g >> 4), (r << 3) | (r >> 2)]);
        }
        out.resize(out.len() + row - w * 3, 0);
    }
    Some(out)
}

/// The value of query parameter `name` in a request target.
fn query<'a>(target: &'a str, name: &str) -> Option<&'a str> {
    target.split_once('?')?.1.split('&').find_map(|kv| { let (k, v) = kv.split_once('=').unwrap_or((kv, "")); (k == name).then_some(v) })
}

/// The value of HTTP header `name` in a request head. Header names are case-insensitive
/// (RFC 9110): browsers send `Sec-WebSocket-Key`, while Node's WebSocket and others lowercase it.
fn header<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    head.lines().skip(1).take_while(|l| !l.is_empty()).find_map(|l| {
        let (n, v) = l.split_once(':')?;
        n.trim().eq_ignore_ascii_case(name).then(|| v.trim())
    })
}

/// Browsers always send Origin; only pages served by this loopback listener may
/// control it, including a forwarded loopback Host port. Native tools without Origin remain trusted local clients.
fn local_origin(head: &str, port: u16) -> bool {
    let Some(origin) = header(head, "Origin") else { return true; };
    if let Some(host) = header(head, "Host") {
        let (name, port_text) = match host.rsplit_once(':') {
            Some((name, port)) => (name, Some(port)), None => (host, None),
        };
        let loopback = matches!(name, "localhost" | "127.0.0.1" | "[::1]");
        let valid_port = port_text.is_none_or(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) && p.parse::<u16>().is_ok());
        if loopback && valid_port && origin == format!("http://{host}") { return true; }
    }
    ["127.0.0.1", "localhost"].iter().any(|host| {
        origin == format!("http://{host}:{port}") || (port == 80 && origin == format!("http://{host}"))
    })
}

fn static_file(web_dir: &str, path: &str) -> Option<Vec<u8>> {
    let root = std::fs::canonicalize(web_dir).ok()?;
    let relative = std::path::Path::new(path.strip_prefix('/')?);
    if !relative.components().all(|c| matches!(c, std::path::Component::Normal(_))) { return None; }
    let file = root.join(relative).canonicalize().ok()?;
    if !file.starts_with(&root) { return None; }
    std::fs::read(file).ok()
}

fn content_type(path: &str) -> &'static str {
    match path.rsplit('.').next() {
        Some("html") | Some("htm") => "text/html; charset=utf-8",
        Some("js") | Some("mjs") => "application/javascript",
        Some("css") => "text/css", Some("json") => "application/json",
        Some("wasm") => "application/wasm", Some("png") => "image/png",
        Some("webp") => "image/webp", Some("svg") => "image/svg+xml",
        Some("txt") => "text/plain; charset=utf-8", Some("yaml") | Some("yml") => "application/yaml",
        _ => "application/octet-stream",
    }
}

fn error_json(why: &str) -> String { format!("{{\"ok\":false,\"error\":\"{}\"}}", json_escape(why)) }

/// Answer an upload: taken for the machine, or refused because it has not taken the last ones yet.
fn queue_upload(stream: &mut TcpStream, shared: &Mutex<Shared>, message: Vec<u8>) {
    // the machine's lock is not held while a client that reads slowly is written to
    let taken = queue_binary(&mut shared.lock().unwrap(), message);
    let _ = if taken { http_response(stream, "200 OK", "application/json", b"{\"ok\":true}") }
            else { http_response(stream, "503 Service Unavailable", "application/json", error_json("uploads are waiting for the machine: try again").as_bytes()) };
}

fn http_response(stream: &mut TcpStream, status: &str, ctype: &str, body: &[u8]) -> std::io::Result<()> {
    write!(stream, "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n", body.len())?;
    // in pieces, so that a write timeout means that not even one of them went: how much of a
    // longer write was sent before its timeout is not reported on every system
    body.chunks(64 << 10).try_for_each(|piece| stream.write_all(piece))
}

/// A connection's place among the most there may be, held by each thread that serves it.
struct Slot(Arc<AtomicUsize>);
impl Drop for Slot {
    fn drop(&mut self) { self.0.fetch_sub(1, Ordering::Relaxed); }
}

/// Serve each connection in a thread of its own, `most` at a time.
fn serve(listener: TcpListener, shared: Arc<Mutex<Shared>>, patience: Duration, most: usize) {
    let open = Arc::new(AtomicUsize::new(0));
    for mut stream in listener.incoming().flatten() {
        // only this thread adds, so no more than `most` can get in
        if open.load(Ordering::Relaxed) >= most {
            // an empty send buffer takes this without waiting for the client. Nobody waits for the
            // request either: one that arrives after the close resets the connection, and its
            // client may see that instead of the answer.
            let _ = http_response(&mut stream, "503 Service Unavailable", "text/plain", b"too many connections");
            continue;
        }
        open.fetch_add(1, Ordering::Relaxed);
        let (shared, slot) = (shared.clone(), Arc::new(Slot(open.clone())));
        std::thread::spawn(move || handle_client(stream, shared, patience, slot));
    }
}

/// The messages of a WebSocket (RFC 6455), whole and unmasked, until it closes or `on` returns false:
/// their opcode (1 text, 2 binary, 9 ping) and data.
fn read_messages(input: &mut impl Read, mut on: impl FnMut(u8, Vec<u8>) -> bool) {
    let mut read_exact = |n: usize| -> Option<Vec<u8>> { let mut v = vec![0u8; n]; input.read_exact(&mut v).ok()?; Some(v) };
    // a message may come in fragments (RFC 6455, section 5.4): its opcode, then what came so far
    let mut open: Option<(u8, Vec<u8>)> = None;
    while let Some(h) = read_exact(2) {
        let op = h[0] & 0xf; let masked = h[1] & 0x80 != 0; let mut len = (h[1] & 0x7f) as u64;
        if op >= 8 && (h[0] & 0x80 == 0 || len > 125) { break; }
        if len == 126 { let Some(e) = read_exact(2) else { break }; len = u16::from_be_bytes([e[0], e[1]]) as u64; }
        else if len == 127 { let Some(e) = read_exact(8) else { break }; len = u64::from_be_bytes(e.try_into().unwrap()); }
        let mask = if masked { let Some(m) = read_exact(4) else { break }; m } else { vec![0; 4] };
        if len > 64 << 20 { break; }
        let Some(mut data) = read_exact(len as usize) else { break };
        if masked { for (i, b) in data.iter_mut().enumerate() { *b ^= mask[i & 3]; } }
        let (op, data) = match (op, open.take()) {
            // a control frame may come between the fragments of a message
            (8.., rest) => { open = rest; (op, data) }
            (0, Some((first, mut message))) => {
                if message.len() + data.len() > 64 << 20 { break; }
                message.append(&mut data);
                if h[0] & 0x80 == 0 { open = Some((first, message)); continue; }
                (first, message)
            }
            // a continuation of nothing, or a new message inside another
            (0, None) | (_, Some(_)) => break,
            (_, None) if h[0] & 0x80 == 0 => { open = Some((op, data)); continue; }
            (_, None) => (op, data),
        };
        if op == 8 || !on(op, data) { break; }
    }
}

/// `GET /api/serial[?port=ID]`, upgraded: a program's end of a serial port of the board, open as long
/// as the socket is. Binary messages are bytes, both ways; a text message sets what it names,
/// `{"baud":N,"dtr":B,"rts":B}`, both lines at once.
fn serve_port(stream: &mut TcpStream, first: &[u8], port: HostPort, slot: Arc<Slot>) {
    let Ok(mut out) = stream.try_clone() else { return };
    let Some((session, rx)) = port.open() else {
        // 1013, try again later
        let _ = out.write_all(&frame(8, &[&1013u16.to_be_bytes()[..], b"the port is open elsewhere"].concat()));
        return;
    };
    let out = Arc::new(Mutex::new(out));
    let to_host = out.clone();
    std::thread::spawn(move || {
        let _slot = slot;
        for data in rx { if to_host.lock().unwrap().write_all(&frame(2, &data)).is_err() { break; } }
    });
    let (mut dtr, mut rts) = (false, false);
    read_messages(&mut first.chain(stream), |op, data| {
        match op {
            9 => return out.lock().unwrap().write_all(&frame(10, &data)).is_ok(),
            2 => session.act(PortEvent::Data(data)),
            1 => {
                let Ok(m) = crate::json::parse_json(&String::from_utf8_lossy(&data)) else { return false };
                let line = |k: &str, was: bool| match m.get(k) { Some(crate::json::Json::Bool(b)) => *b, _ => was };
                if let Some(baud) = m.get("baud").and_then(|v| v.as_i64()).filter(|b| (1..=20_000_000).contains(b)) { session.act(PortEvent::Baud(baud as u32)); }
                let set = (line("dtr", dtr), line("rts", rts));
                if set != (dtr, rts) { (dtr, rts) = set; session.act(PortEvent::Lines { dtr, rts }); }
            }
            _ => {}
        }
        true
    });
}

fn handle_client(mut stream: TcpStream, shared: Arc<Mutex<Shared>>, patience: Duration, slot: Arc<Slot>) {
    if stream.set_write_timeout(Some(patience)).is_err() { return; }
    let deadline = Instant::now() + patience;
    let mut req = Vec::new();
    let mut buf = [0u8; 4096];
    while !req.windows(4).any(|w| w == b"\r\n\r\n") {
        // the head as a whole has the time, not each read: it is short, and one sent byte by byte
        // is a client that holds the thread
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() || stream.set_read_timeout(Some(left)).is_err() { return; }
        match stream.read(&mut buf) { Ok(0) | Err(_) => return, Ok(n) => req.extend_from_slice(&buf[..n]) }
        if req.len() > 65536 { return; }
    }
    let head_end = req.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
    let text = String::from_utf8_lossy(&req[..head_end]);
    let key = header(&text, "Sec-WebSocket-Key").map(str::to_string);
    let (allow_remote, allowed) = { let sh = shared.lock().unwrap(); (sh.allow_remote, sh.allowed_hosts.clone()) };
    if let Err((status, why)) = host_check(&text, &allowed) { let _ = http_response(&mut stream, status, "text/plain", why.as_bytes()); return; }
    let trusted = if allow_remote { same_origin(&text) } else { stream.local_addr().is_ok_and(|addr| local_origin(&text, addr.port())) };
    let Some(key) = key else {
        let method = text.split_whitespace().next().unwrap_or("GET").to_string();
        let target = text.split_whitespace().nth(1).unwrap_or("/").to_string();
        let path = target.split('?').next().unwrap_or("/");
        if let Some(api) = path.strip_prefix("/api/") {
            // the HTTP face of the protocol: the same messages a page sends over its socket
            if !trusted { let _ = http_response(&mut stream, "403 Forbidden", "text/plain", b"foreign Origin denied"); return; }
            if !ROUTES.contains(&(method.as_str(), path)) { let _ = http_response(&mut stream, "404 Not Found", "text/plain", b"no such endpoint"); return; }
            let length = header(&text, "Content-Length").and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
            if length > 64 << 20 { let _ = http_response(&mut stream, "413 Content Too Large", "text/plain", b"too large"); return; }
            let mut body = req[head_end..].to_vec();
            if stream.set_read_timeout(Some(patience)).is_err() { return; }
            while body.len() < length {
                match stream.read(&mut buf) { Ok(0) | Err(_) => return, Ok(n) => body.extend_from_slice(&buf[..n]) }
            }
            body.truncate(length);
            let bad = |stream: &mut TcpStream, why: &str| { let _ = http_response(stream, "400 Bad Request", "application/json", error_json(why).as_bytes()); };
            let ok = |stream: &mut TcpStream| { let _ = http_response(stream, "200 OK", "application/json", b"{\"ok\":true}"); };
            match (method.as_str(), api) {
                ("GET", "device") => { let info = shared.lock().unwrap().info.clone(); let _ = http_response(&mut stream, "200 OK", "application/json", info.as_bytes()); }
                ("GET", "state") => { let state = shared.lock().unwrap().state.clone(); let _ = http_response(&mut stream, "200 OK", "application/json", state.as_bytes()); }
                ("GET", "screenshot.bmp") => { let bmp = bmp_from_frame(&shared.lock().unwrap().frame); match bmp {
                    Some(bmp) => { let _ = http_response(&mut stream, "200 OK", "image/bmp", &bmp); }
                    None => { let _ = http_response(&mut stream, "503 Service Unavailable", "text/plain", b"no frame yet"); }
                } }
                ("GET", "speaker.wav") => {
                    let wav = shared.lock().unwrap().speaker.as_ref().map(|(rate, ch, ring)| {
                        let mut w = crate::audio::wav_header(*rate, *ch, (ring.len() / *ch.max(&1) as usize) as u64).to_vec();
                        w.extend(ring.iter().flat_map(|s| s.to_le_bytes()));
                        w
                    });
                    match wav {
                        Some(wav) => { let _ = http_response(&mut stream, "200 OK", "audio/wav", &wav); }
                        None => { let _ = http_response(&mut stream, "503 Service Unavailable", "text/plain", b"nothing has played yet"); }
                    }
                }
                // the message is checked against the protocol here and applied by the machine,
                // which answers whether it could (a part the device lacks, a key it does not have)
                ("POST", "command") => {
                    let text = String::from_utf8_lossy(&body).to_string();
                    if let Err(e) = crate::protocol::check_message(&text) {
                        let _ = http_response(&mut stream, "400 Bad Request", "application/json", error_json(&e).as_bytes());
                        return;
                    }
                    let (tx, rx) = std::sync::mpsc::sync_channel(1);
                    shared.lock().unwrap().incoming.push_back((text, Some(tx)));
                    match rx.recv_timeout(REPLY_WAIT) {
                        Ok(Ok(())) => ok(&mut stream),
                        Ok(Err(e)) => { let _ = http_response(&mut stream, "422 Unprocessable Content", "application/json", error_json(&e).as_bytes()); }
                        // still queued: the machine applies it when it next polls its input
                        Err(_) => { let _ = http_response(&mut stream, "202 Accepted", "application/json", b"{\"ok\":true,\"queued\":true}"); }
                    }
                }
                // POST /api/firmware[?offset=0x10000]: the body is the image
                ("POST", "firmware") => {
                    let offset = match query(&target, "offset") {
                        None => Some(u32::MAX),
                        Some(v) => match v.strip_prefix("0x") { Some(hex) => u32::from_str_radix(hex, 16).ok(), None => v.parse().ok() }.filter(|&o| o != u32::MAX),
                    };
                    let Some(offset) = offset else { bad(&mut stream, "offset is a number, decimal or 0x…"); return };
                    if body.is_empty() { bad(&mut stream, "no image in the body"); return; }
                    let mut m = vec![6u8]; m.extend_from_slice(&offset.to_le_bytes()); m.extend_from_slice(&body);
                    queue_upload(&mut stream, &shared, m);
                }
                // POST /api/camera[?width=W&height=H[&live=1]]: RGBA pixels of that size, or an image file
                ("POST", "camera") => {
                    let num = |k: &str| query(&target, k).map_or(Some(0), |v| v.parse::<u32>().ok());
                    let (Some(width), Some(height), Some(live)) = (num("width"), num("height"), num("live")) else { bad(&mut stream, "width, height and live are numbers"); return };
                    let mut m = vec![9u8];
                    m.extend_from_slice(&width.to_le_bytes()); m.extend_from_slice(&height.to_le_bytes()); m.push((live != 0) as u8);
                    m.extend_from_slice(&body);
                    queue_upload(&mut stream, &shared, m);
                }
                ("POST", "sd") if body.len() < 1 << 20 => bad(&mut stream, "a card image is at least 1 MiB"),
                ("POST", "sd") => { let mut m = vec![7u8]; m.extend_from_slice(&body); queue_upload(&mut stream, &shared, m); }
                ("GET", "serial") => { let _ = http_response(&mut stream, "426 Upgrade Required", "text/plain", b"a WebSocket"); }
                // the document that describes the API is served from the embedded assets
                ("GET", "openapi.yaml") => { let assets = shared.lock().unwrap().assets; match assets.iter().find(|(name, _)| *name == path) {
                    Some((_, body)) => { let _ = http_response(&mut stream, "200 OK", content_type(path), body); }
                    None => { let _ = http_response(&mut stream, "404 Not Found", "text/plain", b"not built in"); }
                } }
                _ => { let _ = http_response(&mut stream, "404 Not Found", "text/plain", b"no such endpoint"); }
            }
            return;
        }
        // plain HTTP: serve a file, from the directory if there is one, else from memory
        let path = if path == "/" { "/index.html" } else { path };
        let (web_dir, assets) = { let sh = shared.lock().unwrap(); (sh.web_dir.clone(), sh.assets) };
        let from_dir = if web_dir.is_empty() { None } else { static_file(&web_dir, path).or_else(|| if path == "/index.html" { static_file(&web_dir, "/run.html") } else { None }) };
        let body = from_dir.or_else(|| assets.iter().find(|(name, _)| *name == path).map(|(_, bytes)| bytes.to_vec()));
        let ctype = content_type(path);
        let (status, body, ctype) = match body { Some(b) => ("200 OK", b, ctype), None => ("404 Not Found", b"not found".to_vec(), "text/plain") };
        let _ = http_response(&mut stream, status, ctype, &body);
        return;
    };
    if !trusted {
        let _ = http_response(&mut stream, "403 Forbidden", "text/plain", b"foreign Origin denied");
        return;
    }
    let target = text.split_whitespace().nth(1).unwrap_or("/");
    let port = match target.split('?').next() {
        Some("/api/serial") => {
            let wanted = query(target, "port");
            let port = shared.lock().unwrap().ports.iter().find(|(id, _)| wanted.is_none_or(|w| w == id)).map(|p| p.1.clone());
            if port.is_none() { let _ = http_response(&mut stream, "404 Not Found", "text/plain", b"no such serial port"); return; }
            port
        }
        _ => None,
    };
    // from here on silence is no fault, and a client that reads slowly has a queue that drops
    if stream.set_read_timeout(None).is_err() || stream.set_write_timeout(None).is_err() { return; }
    let Ok(mut out) = stream.try_clone() else { return; };
    let accept = b64(&sha1(format!("{}258EAFA5-E914-47DA-95CA-C5AB0DC85B11", key).as_bytes()));
    if write!(stream, "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n").is_err() { return; }
    let _ = stream.set_nodelay(true);
    if let Some(port) = port { serve_port(&mut stream, &req[head_end..], port, slot); return; }
    let (tx, rx) = std::sync::mpsc::sync_channel::<Vec<u8>>(256);
    let hello = {
        let mut sh = shared.lock().unwrap();
        let hello = sh.hello.clone();
        sh.clients.push(Client { tx: tx.clone(), peer: stream.peer_addr().ok() });
        hello
    };
    // Register and snapshot atomically, then write without the emulator's mutex.
    // Live frames can queue immediately but always follow the complete snapshot.
    let writer_slot = slot.clone();
    std::thread::spawn(move || {
        let _slot = writer_slot;
        for f in hello.into_iter().chain(rx) { if out.write_all(&f).is_err() { break; } }
    });
    // A TCP read may have included the first frame after the HTTP head.
    let mut input = req[head_end..].chain(&mut stream);
    read_messages(&mut input, |op, data| match op {
        9 => tx.send(frame(10, &data)).is_ok(),
        1 => { shared.lock().unwrap().incoming.push_back((String::from_utf8_lossy(&data).to_string(), None)); true }
        2 => { queue_binary(&mut shared.lock().unwrap(), data); true }
        _ => true,
    });
    let mut sh = shared.lock().unwrap();
    let me = stream.peer_addr().ok();
    sh.clients.retain(|c| c.peer != me);
}

/// Tiny JSON helpers for the few message shapes the UI sends.
pub fn json_str(msg: &str, key: &str) -> Option<String> {
    crate::json::parse_json(msg).ok()?.get(key)?.scalar_text()
}
pub fn json_escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() { match c { '"' => o.push_str("\\\""), '\\' => o.push_str("\\\\"), '\n' => o.push_str("\\n"), '\r' => o.push_str("\\r"), c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)), c => o.push(c) } }
    o
}

#[cfg(test)]
mod tests;
