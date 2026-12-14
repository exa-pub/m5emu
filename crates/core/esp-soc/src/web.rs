//! Minimal HTTP + WebSocket (RFC 6455) server for the board UI — no external crates.
//! Text frames carry JSON; binary frames carry TFT frames (type 1) and audio (type 2).
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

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
    pub incoming: VecDeque<String>,
    pub incoming_bin: VecDeque<Vec<u8>>,
    pub web_dir: String,
    pub hello: Vec<Vec<u8>>,     // frames sent to every new client (board description etc.)
    /// files served from memory when `web_dir` is empty or does not have them: (path, bytes)
    pub assets: &'static [(&'static str, &'static [u8])],
    /// accept pages from other hosts (the listener is not on loopback): same-origin only
    pub allow_remote: bool,
    /// the latest state message, for `GET /api/state`
    pub state: String,
    /// what the machine is (the hello message), for `GET /api/device`
    pub info: String,
    /// the latest display message (type 1), for `GET /api/screenshot.bmp`
    pub frame: Vec<u8>,
}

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
                                                  assets, allow_remote, state: String::new(), info: String::new(), frame: Vec::new() }));
        let s2 = shared.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let s3 = s2.clone();
                std::thread::spawn(move || handle_client(stream, s3));
            }
        });
        Ok(WebServer { shared, port })
    }
    /// A server with no sockets: everything sent is queued for whoever drains `take_outbox`
    /// (the wasm glue), and input arrives through `push_incoming*`. Same protocol, no transport.
    pub fn queued() -> WebServer {
        WebServer { shared: Arc::new(Mutex::new(Shared { queue: true, outbox: VecDeque::new(), clients: Vec::new(), incoming: VecDeque::new(), incoming_bin: VecDeque::new(), web_dir: String::new(), hello: Vec::new(),
                                                         assets: NO_ASSETS, allow_remote: false, state: String::new(), info: String::new(), frame: Vec::new() })), port: 0 }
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
    pub fn push_incoming(&self, s: String) { self.shared.lock().unwrap().incoming.push_back(s); }
    pub fn push_incoming_bin(&self, d: Vec<u8>) { queue_binary(&mut self.shared.lock().unwrap(), d); }
    pub fn set_hello(&self, frames: Vec<Vec<u8>>) { self.shared.lock().unwrap().hello = frames; }
    pub fn set_state(&self, state: String) { self.shared.lock().unwrap().state = state; }
    pub fn set_info(&self, info: String) { let mut sh = self.shared.lock().unwrap(); if sh.info != info { sh.info = info; } }
    pub fn set_frame(&self, frame: Vec<u8>) { self.shared.lock().unwrap().frame = frame; }
    /// Only socket clients replay a late-join snapshot; queued consumers use the live outbox.
    pub fn needs_hello(&self) -> bool { !self.shared.lock().unwrap().queue }
    pub fn poll_incoming(&self) -> Vec<String> { let mut sh = self.shared.lock().unwrap(); sh.incoming.drain(..).collect() }
    pub fn poll_incoming_bin(&self) -> Vec<Vec<u8>> { let mut sh = self.shared.lock().unwrap(); sh.incoming_bin.drain(..).collect() }
    pub fn clients(&self) -> usize { self.shared.lock().unwrap().clients.len() }
}

/// Queue a binary message from a page. Microphone audio (type 3) is a stream: it is bounded
/// and the oldest chunk goes when the machine is not keeping up. Uploads are never dropped
/// while there is room for a handful of them.
fn queue_binary(sh: &mut Shared, d: Vec<u8>) {
    if d.first() == Some(&3) {
        while sh.incoming_bin.iter().filter(|m| m.first() == Some(&3)).count() >= 32 {
            let Some(i) = sh.incoming_bin.iter().position(|m| m.first() == Some(&3)) else { break };
            sh.incoming_bin.remove(i);
        }
        sh.incoming_bin.push_back(d);
    } else if sh.incoming_bin.iter().filter(|m| m.first() != Some(&3)).count() < 8 {
        sh.incoming_bin.push_back(d);
    }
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

fn http_response(stream: &mut TcpStream, status: &str, ctype: &str, body: &[u8]) -> std::io::Result<()> {
    write!(stream, "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n", body.len())?;
    stream.write_all(body)
}

fn handle_client(mut stream: TcpStream, shared: Arc<Mutex<Shared>>) {
    let mut req = Vec::new();
    let mut buf = [0u8; 4096];
    while !req.windows(4).any(|w| w == b"\r\n\r\n") {
        match stream.read(&mut buf) { Ok(0) | Err(_) => return, Ok(n) => req.extend_from_slice(&buf[..n]) }
        if req.len() > 65536 { return; }
    }
    let head_end = req.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
    let text = String::from_utf8_lossy(&req[..head_end]);
    let key = header(&text, "Sec-WebSocket-Key").map(str::to_string);
    let allow_remote = shared.lock().unwrap().allow_remote;
    let trusted = if allow_remote { same_origin(&text) } else { stream.local_addr().is_ok_and(|addr| local_origin(&text, addr.port())) };
    let Some(key) = key else {
        let method = text.split_whitespace().next().unwrap_or("GET").to_string();
        let target = text.split_whitespace().nth(1).unwrap_or("/").to_string();
        let path = target.split('?').next().unwrap_or("/");
        if let Some(api) = path.strip_prefix("/api/") {
            // the HTTP face of the protocol: the same messages a page sends over its socket
            if !trusted { let _ = http_response(&mut stream, "403 Forbidden", "text/plain", b"foreign Origin denied"); return; }
            let length = header(&text, "Content-Length").and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
            if length > 64 << 20 { let _ = http_response(&mut stream, "413 Content Too Large", "text/plain", b"too large"); return; }
            let mut body = req[head_end..].to_vec();
            while body.len() < length {
                match stream.read(&mut buf) { Ok(0) | Err(_) => return, Ok(n) => body.extend_from_slice(&buf[..n]) }
            }
            body.truncate(length);
            let ok = |stream: &mut TcpStream| { let _ = http_response(stream, "200 OK", "application/json", b"{\"ok\":true}"); };
            match (method.as_str(), api) {
                ("GET", "device") => { let info = shared.lock().unwrap().info.clone(); let _ = http_response(&mut stream, "200 OK", "application/json", info.as_bytes()); }
                ("GET", "state") => { let state = shared.lock().unwrap().state.clone(); let _ = http_response(&mut stream, "200 OK", "application/json", state.as_bytes()); }
                ("GET", "screenshot.bmp") => match bmp_from_frame(&shared.lock().unwrap().frame) {
                    Some(bmp) => { let _ = http_response(&mut stream, "200 OK", "image/bmp", &bmp); }
                    None => { let _ = http_response(&mut stream, "503 Service Unavailable", "text/plain", b"no frame yet"); }
                },
                ("POST", "command") => { shared.lock().unwrap().incoming.push_back(String::from_utf8_lossy(&body).to_string()); ok(&mut stream); }
                // POST /api/firmware[?offset=0x10000]: the body is the image
                ("POST", "firmware") => {
                    let offset = query(&target, "offset").and_then(|v| u32::from_str_radix(v.trim_start_matches("0x"), if v.starts_with("0x") { 16 } else { 10 }).ok()).unwrap_or(u32::MAX);
                    let mut m = vec![6u8]; m.extend_from_slice(&offset.to_le_bytes()); m.extend_from_slice(&body);
                    queue_binary(&mut shared.lock().unwrap(), m); ok(&mut stream);
                }
                // POST /api/camera[?width=W&height=H[&live=1]]: RGBA pixels of that size, or an image file
                ("POST", "camera") => {
                    let num = |k: &str| query(&target, k).and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
                    let mut m = vec![9u8];
                    m.extend_from_slice(&num("width").to_le_bytes()); m.extend_from_slice(&num("height").to_le_bytes()); m.push((num("live") != 0) as u8);
                    m.extend_from_slice(&body);
                    queue_binary(&mut shared.lock().unwrap(), m); ok(&mut stream);
                }
                ("POST", "sd") => { let mut m = vec![7u8]; m.extend_from_slice(&body); queue_binary(&mut shared.lock().unwrap(), m); ok(&mut stream); }
                // documents that describe the API (its OpenAPI file) are served from the embedded assets
                ("GET", _) if shared.lock().unwrap().assets.iter().any(|(name, _)| *name == path) => {
                    let body = shared.lock().unwrap().assets.iter().find(|(name, _)| *name == path).map(|(_, bytes)| bytes.to_vec()).unwrap_or_default();
                    let _ = http_response(&mut stream, "200 OK", content_type(path), &body);
                }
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
    let Ok(mut out) = stream.try_clone() else { return; };
    let accept = b64(&sha1(format!("{}258EAFA5-E914-47DA-95CA-C5AB0DC85B11", key).as_bytes()));
    if write!(stream, "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n").is_err() { return; }
    let _ = stream.set_nodelay(true);
    let (tx, rx) = std::sync::mpsc::sync_channel::<Vec<u8>>(256);
    let hello = {
        let mut sh = shared.lock().unwrap();
        let hello = sh.hello.clone();
        sh.clients.push(Client { tx: tx.clone(), peer: stream.peer_addr().ok() });
        hello
    };
    // Register and snapshot atomically, then write without the emulator's mutex.
    // Live frames can queue immediately but always follow the complete snapshot.
    std::thread::spawn(move || {
        for f in hello.into_iter().chain(rx) { if out.write_all(&f).is_err() { break; } }
    });
    // read loop
    // A TCP read may have included the first frame after the HTTP head.
    let mut input = req[head_end..].chain(&mut stream);
    let mut read_exact = |n: usize| -> Option<Vec<u8>> { let mut v = vec![0u8; n]; input.read_exact(&mut v).ok()?; Some(v) };
    while let Some(h) = read_exact(2) {
        let op = h[0] & 0xf; let masked = h[1] & 0x80 != 0; let mut len = (h[1] & 0x7f) as u64;
        if op >= 8 && (h[0] & 0x80 == 0 || len > 125) { break; }
        if len == 126 { let Some(e) = read_exact(2) else { break }; len = u16::from_be_bytes([e[0], e[1]]) as u64; }
        else if len == 127 { let Some(e) = read_exact(8) else { break }; len = u64::from_be_bytes(e.try_into().unwrap()); }
        let mask = if masked { let Some(m) = read_exact(4) else { break }; m } else { vec![0; 4] };
        if len > 64 << 20 { break; }
        let Some(mut data) = read_exact(len as usize) else { break };
        if masked { for (i, b) in data.iter_mut().enumerate() { *b ^= mask[i & 3]; } }
        match op {
            8 => break,
            9 => { if tx.send(frame(10, &data)).is_err() { break; } }
            1 => { shared.lock().unwrap().incoming.push_back(String::from_utf8_lossy(&data).to_string()); }
            2 => queue_binary(&mut shared.lock().unwrap(), data),
            _ => {}
        }
    }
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
