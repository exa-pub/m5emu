use super::*;
use std::sync::mpsc;
use std::time::Duration;

/// Dropped, it closes the socket and then waits for the handler: fields drop in this order. A
/// `shutdown` would not do: the client's side stays, and with its receive window full of what the
/// test did not read the server's write waits for ever.
struct Connection {
    socket: TcpStream,
    _handler: Handler,
}

struct Handler(Option<std::thread::JoinHandle<()>>);

impl Drop for Handler {
    fn drop(&mut self) { self.0.take().unwrap().join().unwrap(); }
}

impl Connection {
    fn new(web: &WebServer) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let socket = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        socket.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let shared = web.shared.clone();
        let handler = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            handle_client(stream, shared);
        });
        Self { socket, _handler: Handler(Some(handler)) }
    }

    fn handshake(&mut self, origin: Option<&str>) {
        let origin = origin.map(|o| format!("Origin: {o}\r\n")).unwrap_or_default();
        write!(self.socket, "GET /ws HTTP/1.1\r\nHost: localhost\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n{origin}\r\n").unwrap();
    }

    fn head(&mut self) -> String {
        let mut bytes = Vec::new();
        while !bytes.ends_with(b"\r\n\r\n") {
            let mut byte = [0];
            self.socket.read_exact(&mut byte).unwrap();
            bytes.push(byte[0]);
            assert!(bytes.len() < 4096);
        }
        String::from_utf8(bytes).unwrap()
    }

    fn expect_frame(&mut self, opcode: u8, payload: &[u8]) {
        let expected = frame(opcode, payload);
        let mut actual = vec![0; expected.len()];
        self.socket.read_exact(&mut actual).unwrap();
        assert_eq!(actual, expected);
    }
}

fn socket_web() -> WebServer {
    let web = WebServer::queued();
    web.shared.lock().unwrap().queue = false;
    web
}

fn masked_frame(opcode: u8, payload: &[u8]) -> Vec<u8> {
    assert!(payload.len() < 126);
    let mask = [0x31, 0x42, 0x53, 0x64];
    let mut bytes = vec![0x80 | opcode, 0x80 | payload.len() as u8];
    bytes.extend_from_slice(&mask);
    bytes.extend(payload.iter().enumerate().map(|(i, b)| b ^ mask[i & 3]));
    bytes
}

#[test]
fn websocket_key_header_matches_any_case() {
    for line in ["Sec-WebSocket-Key: abc==", "sec-websocket-key: abc==", "SEC-WEBSOCKET-KEY:abc==", "Sec-Websocket-Key :  abc==  "] {
        let head = format!("GET /ws HTTP/1.1\r\nHost: x\r\n{line}\r\nUpgrade: websocket\r\n\r\n");
        assert_eq!(header(&head, "Sec-WebSocket-Key"), Some("abc=="), "{line}");
    }
    assert_eq!(header("GET / HTTP/1.1\r\nHost: x\r\n\r\n", "Sec-WebSocket-Key"), None);
    assert_eq!(header("GET /Sec-WebSocket-Key: HTTP/1.1\r\n\r\n", "GET /Sec-WebSocket-Key"), None);
    assert_eq!(header("GET / HTTP/1.1\r\n\r\nOrigin: fake", "Origin"), None);
}

#[test]
fn websocket_accept_matches_rfc_6455_example() {
    let key = "dGhlIHNhbXBsZSBub25jZQ==";
    assert_eq!(b64(&sha1(format!("{}258EAFA5-E914-47DA-95CA-C5AB0DC85B11", key).as_bytes())), "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=");
}

#[test]
fn json_fields_are_top_level_and_strings_decode_unicode() {
    assert_eq!(json_str(r#"{"nested":{"t":"knob"},"t":"serial"}"#, "t").as_deref(), Some("serial"));
    assert_eq!(json_str(r#"{"t":"serial","line":"\uD83D\uDE80"}"#, "line").as_deref(), Some("🚀"));
    assert_eq!(json_str(r#"{"line":"unfinished}"#, "line"), None);
    assert_eq!(json_str(r#"{"d":1e2}"#, "d").as_deref(), Some("100"));
}

#[test]
fn websocket_origin_requires_this_loopback_port_when_present() {
    for origin in ["http://127.0.0.1:8766", "http://localhost:8766"] {
        assert!(local_origin(&format!("GET / HTTP/1.1\r\nOrigin: {origin}\r\n\r\n"), 8766));
    }
    for origin in ["null", "https://localhost:8766", "http://localhost:8765", "http://localhost.evil:8766", "http://127.0.0.1:8766/", "http://127.0.0.1:8766@evil"] {
        assert!(!local_origin(&format!("GET / HTTP/1.1\r\nOrigin: {origin}\r\n\r\n"), 8766), "{origin}");
    }
    assert!(local_origin("GET / HTTP/1.1\r\n\r\n", 8766), "native tools omit Origin");
    assert!(local_origin("GET / HTTP/1.1\r\nOrigin: http://localhost\r\n\r\n", 80));
}

#[test]
fn websocket_rejects_foreign_origin_before_registering_client() {
    let web = socket_web();
    let mut connection = Connection::new(&web);
    connection.handshake(Some("https://example.com"));
    assert!(connection.head().starts_with("HTTP/1.1 403 Forbidden\r\n"));
    assert_eq!(web.clients(), 0);
}

#[test]
fn websocket_snapshot_precedes_live_frames_and_ping_gets_pong() {
    let web = socket_web();
    web.set_hello(vec![frame(1, b"board"), frame(2, b"snapshot")]);
    let mut connection = Connection::new(&web);
    let origin = format!("http://localhost:{}", connection.socket.peer_addr().unwrap().port());
    connection.handshake(Some(&origin));
    assert!(connection.head().starts_with("HTTP/1.1 101 Switching Protocols\r\n"));
    connection.expect_frame(1, b"board");
    web.send_text("live");
    connection.socket.write_all(&masked_frame(9, b"ping payload")).unwrap();
    connection.socket.write_all(&masked_frame(9, b"")).unwrap();
    connection.expect_frame(2, b"snapshot");
    connection.expect_frame(1, b"live");
    connection.expect_frame(10, b"ping payload");
    connection.expect_frame(10, b"");
    assert!(web.poll_incoming().is_empty());
}

#[test]
fn websocket_preserves_frame_received_with_http_head() {
    let web = socket_web();
    let mut connection = Connection::new(&web);
    let mut request = b"GET / HTTP/1.1\r\nHost: 127.0.0.1\r\nSec-WebSocket-Key: abc==\r\n\r\n".to_vec();
    request.extend(masked_frame(9, b"already buffered"));
    connection.socket.write_all(&request).unwrap();
    assert!(connection.head().starts_with("HTTP/1.1 101 Switching Protocols\r\n"));
    connection.expect_frame(10, b"already buffered");
}

#[test]
fn slow_snapshot_client_does_not_hold_emulator_mutex() {
    let web = socket_web();
    web.set_hello(vec![frame(2, &vec![0x5a; 16 << 20])]);
    let mut connection = Connection::new(&web);
    connection.handshake(None);
    assert!(connection.head().starts_with("HTTP/1.1 101 Switching Protocols\r\n"));
    let mut frame_header = [0; 10];
    connection.socket.read_exact(&mut frame_header).unwrap();
    assert_eq!(frame_header[0], 0x82);
    // Stop reading mid-snapshot. A socket write now blocks independently of the
    // emulator; its state and bounded live queue must remain usable.
    let (tx, rx) = mpsc::channel();
    let emulator = std::thread::spawn(move || {
        for _ in 0..300 { web.send_text("live"); }
        web.push_incoming("input".into());
        tx.send(web.poll_incoming()).unwrap();
    });
    let result = rx.recv_timeout(Duration::from_secs(2));
    drop(connection);
    emulator.join().unwrap();
    assert_eq!(result.unwrap(), vec!["input"]);
}

struct StaticRoot(std::path::PathBuf);

impl StaticRoot {
    fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("esp-soc-web-{}-{id}", std::process::id()));
        std::fs::create_dir_all(path.join("public")).unwrap();
        Self(path)
    }
    fn public(&self) -> String { self.0.join("public").to_string_lossy().into_owned() }
}

impl Drop for StaticRoot {
    fn drop(&mut self) { std::fs::remove_dir_all(&self.0).unwrap(); }
}

#[test]
fn static_files_stay_in_root_and_unknown_content_is_not_html() {
    let root = StaticRoot::new();
    std::fs::write(root.0.join("secret"), b"private").unwrap();
    std::fs::write(root.0.join("public/blob.bin"), b"<script>bad()</script>").unwrap();
    assert_eq!(static_file(&root.public(), "/../secret"), None);
    assert_eq!(static_file(&root.public(), "//secret"), None);
    assert_eq!(static_file(&root.public(), "secret"), None);
    let web = socket_web();
    web.shared.lock().unwrap().web_dir = root.public();
    let mut connection = Connection::new(&web);
    connection.socket.write_all(b"GET /blob.bin HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap();
    let head = connection.head();
    assert!(head.starts_with("HTTP/1.1 200 OK\r\n"));
    assert!(head.contains("Content-Type: application/octet-stream\r\n"));
    assert!(head.contains("X-Content-Type-Options: nosniff\r\n"));
    let mut body = Vec::new();
    connection.socket.read_to_end(&mut body).unwrap();
    assert_eq!(body, b"<script>bad()</script>");
    assert_eq!(content_type("/run.html"), "text/html; charset=utf-8");
}

#[cfg(unix)]
#[test]
fn static_symlinks_cannot_escape_root() {
    let root = StaticRoot::new();
    std::fs::write(root.0.join("secret"), b"private").unwrap();
    std::fs::write(root.0.join("public/data.txt"), b"public").unwrap();
    std::os::unix::fs::symlink("../secret", root.0.join("public/leak.txt")).unwrap();
    std::os::unix::fs::symlink("data.txt", root.0.join("public/alias.txt")).unwrap();
    assert_eq!(static_file(&root.public(), "/leak.txt"), None);
    assert_eq!(static_file(&root.public(), "/alias.txt"), Some(b"public".to_vec()));
}

#[test]
fn websocket_origin_accepts_matching_forwarded_loopback_host() {
    for host in ["localhost:9000", "127.0.0.1:9000", "[::1]:9000", "localhost"] {
        let request = format!("GET /ws HTTP/1.1\r\nHost: {host}\r\nOrigin: http://{host}\r\n\r\n");
        assert!(local_origin(&request, 8080), "{host}");
    }
    for host in ["localhost.evil:9000", "evil:9000", "127.0.0.1:9000@evil", "localhost:65536", "localhost:", "localhost:+80"] {
        let request = format!("GET /ws HTTP/1.1\r\nHost: {host}\r\nOrigin: http://{host}\r\n\r\n");
        assert!(!local_origin(&request, 8080), "{host}");
    }
    assert!(!local_origin("GET /ws HTTP/1.1\r\nHost: localhost:9000\r\nOrigin: http://localhost:9001\r\n\r\n", 8080));
}

/// One request on a fresh connection: the response's head and body.
fn exchange(web: &WebServer, request: &str) -> (String, Vec<u8>) {
    let mut connection = Connection::new(web);
    connection.socket.write_all(request.as_bytes()).unwrap();
    let head = connection.head();
    let mut body = Vec::new();
    connection.socket.read_to_end(&mut body).unwrap();
    (head, body)
}

#[test]
fn requests_must_name_this_server_by_ip_localhost_or_an_allowed_name() {
    let allowed = vec!["mybox.lan".to_string()];
    for host in ["localhost", "localhost:8080", "LOCALHOST.:8080", "127.0.0.1:8080", "192.168.1.5:8080", "10.0.0.1", "[::1]:8080", "[fe80::1]", "mybox.lan", "MyBox.lan.:9000"] {
        assert_eq!(host_check(&format!("GET / HTTP/1.1\r\nHost: {host}\r\n\r\n"), &allowed), Ok(()), "{host}");
    }
    for host in ["evil.example", "evil.example:8080", "localhost.evil.example:8080", "sub.localhost", "otherbox.lan", "1.2.3.4.evil.example"] {
        assert_eq!(host_check(&format!("GET / HTTP/1.1\r\nHost: {host}\r\n\r\n"), &allowed).map_err(|e| e.0), Err("403 Forbidden"), "{host}");
    }
    for host in ["", ":8080", "localhost:99999", "localhost:80a", "[zz]:1", "[::1]x", "a b", "evil@localhost", "localhost/x"] {
        assert_eq!(host_check(&format!("GET / HTTP/1.1\r\nHost: {host}\r\n\r\n"), &allowed).map_err(|e| e.0), Err("400 Bad Request"), "{host:?}");
    }
    assert_eq!(host_check("GET / HTTP/1.1\r\n\r\n", &allowed).map_err(|e| e.0), Err("400 Bad Request"), "no Host");
    assert_eq!(host_check("GET / HTTP/1.1\r\nHost: localhost\r\nhost: localhost\r\n\r\n", &allowed).map_err(|e| e.0), Err("400 Bad Request"), "two Hosts");
}

/// DNS rebinding: a page of evil.example whose name now resolves to the emulator's address
/// addresses its requests to evil.example, which its browser takes for its own origin.
#[test]
fn a_rebound_page_is_refused_even_with_a_matching_origin() {
    let web = socket_web();
    web.shared.lock().unwrap().allow_remote = true;
    web.set_state("{\"t\":\"state\"}".into());
    let get = |host: &str| exchange(&web, &format!("GET /api/state HTTP/1.1\r\nHost: {host}\r\nOrigin: http://{host}\r\n\r\n"));
    let (head, _) = get("evil.example:8080");
    assert!(head.starts_with("HTTP/1.1 403 Forbidden\r\n"), "{head}");
    let (head, body) = get("localhost:8080");
    assert!(head.starts_with("HTTP/1.1 200 OK\r\n"), "{head}");
    assert_eq!(body, b"{\"t\":\"state\"}");
    assert!(get("192.168.1.5:8080").0.starts_with("HTTP/1.1 200 OK\r\n"), "an IP address cannot be rebound");
    assert!(get("mybox.lan:8080").0.starts_with("HTTP/1.1 403"));
    web.allow_hosts(&["MyBox.lan".into()]);
    assert!(get("mybox.lan:8080").0.starts_with("HTTP/1.1 200 OK\r\n"), "a name the user allowed");
    // pages and the WebSocket alike
    let (head, _) = exchange(&web, "GET /index.html HTTP/1.1\r\nHost: evil.example\r\n\r\n");
    assert!(head.starts_with("HTTP/1.1 403"), "{head}");
    let (head, _) = exchange(&web, "GET /ws HTTP/1.1\r\nHost: evil.example\r\nOrigin: http://evil.example\r\nSec-WebSocket-Key: abc==\r\n\r\n");
    assert!(head.starts_with("HTTP/1.1 403"), "{head}");
    assert_eq!(web.clients(), 0);
    let (head, _) = exchange(&web, "GET /api/state HTTP/1.1\r\n\r\n");
    assert!(head.starts_with("HTTP/1.1 400 Bad Request\r\n"), "no Host: {head}");
}

fn post(web: &WebServer, path: &str, body: &str) -> (String, Vec<u8>) {
    exchange(web, &format!("POST {path} HTTP/1.1\r\nHost: localhost\r\nContent-Length: {}\r\n\r\n{body}", body.len()))
}

/// Answer the API's messages as a machine would: `jump` is refused, the rest applied.
fn answer_messages(web: &WebServer, n: usize) -> std::thread::JoinHandle<Vec<String>> {
    let web = web.clone();
    std::thread::spawn(move || {
        let mut seen = Vec::new();
        while seen.len() < n {
            for (m, reply) in web.poll_incoming_replies() {
                let r = if m.contains("\"name\":\"jump\"") { Err("core2-v1.3 has no key named \"jump\"".to_string()) } else { Ok(()) };
                reply.unwrap().send(r).unwrap();
                seen.push(m);
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        seen
    })
}

#[test]
fn commands_are_answered_with_what_became_of_them() {
    let web = socket_web();
    for bad in ["", "not json", "{\"t\":\"fly\"}", "{\"t\":\"touch\",\"x\":1}", "{\"t\":\"gpio\",\"pin\":99}"] {
        let (head, body) = post(&web, "/api/command", bad);
        assert!(head.starts_with("HTTP/1.1 400 Bad Request\r\n"), "{bad}: {head}");
        assert!(String::from_utf8(body).unwrap().starts_with("{\"ok\":false,\"error\":\""), "{bad}");
    }
    assert!(web.poll_incoming().is_empty(), "nothing malformed reaches the machine");
    let machine = answer_messages(&web, 2);
    let (head, body) = post(&web, "/api/command", r#"{"t":"board","cmd":{"t":"key","name":"A","down":true}}"#);
    assert!(head.starts_with("HTTP/1.1 200 OK\r\n"), "{head}");
    assert_eq!(body, b"{\"ok\":true}");
    let (head, body) = post(&web, "/api/command", r#"{"t":"board","cmd":{"t":"key","name":"jump","down":true}}"#);
    assert!(head.starts_with("HTTP/1.1 422 "), "{head}");
    assert_eq!(String::from_utf8(body).unwrap(), r#"{"ok":false,"error":"core2-v1.3 has no key named \"jump\""}"#);
    assert_eq!(machine.join().unwrap().len(), 2);
}

#[test]
fn every_route_answers_and_nothing_else_does() {
    let web = socket_web();
    web.shared.lock().unwrap().assets = &[("/api/openapi.yaml", b"openapi: 3.1.0\n" as &[u8])];
    let machine = answer_messages(&web, 1);
    for &(method, path) in ROUTES {
        let body = if path == "/api/command" { r#"{"t":"reset"}"# } else { "" };
        let (head, _) = exchange(&web, &format!("{method} {path} HTTP/1.1\r\nHost: localhost\r\nContent-Length: {}\r\n\r\n{body}", body.len()));
        assert!(!head.starts_with("HTTP/1.1 404"), "{method} {path}: {head}");
    }
    machine.join().unwrap();
    for (method, path) in [("GET", "/api/command"), ("POST", "/api/state"), ("PUT", "/api/sd"), ("GET", "/api/nothing"), ("DELETE", "/api/firmware")] {
        let (head, _) = exchange(&web, &format!("{method} {path} HTTP/1.1\r\nHost: localhost\r\nContent-Length: 0\r\n\r\n"));
        assert!(head.starts_with("HTTP/1.1 404"), "{method} {path}: {head}");
    }
}

#[test]
fn the_speaker_s_last_seconds_are_a_wav_file() {
    let web = socket_web();
    let (head, _) = exchange(&web, "GET /api/speaker.wav HTTP/1.1\r\nHost: localhost\r\n\r\n");
    assert!(head.starts_with("HTTP/1.1 503"), "nothing played yet: {head}");
    // two seconds of silence, then sound: only the last SPEAKER_SECONDS stay
    web.push_speaker(100, 2, 1200, &[7, -7, 8, -8]);
    let (head, body) = exchange(&web, "GET /api/speaker.wav HTTP/1.1\r\nHost: localhost\r\n\r\n");
    assert!(head.starts_with("HTTP/1.1 200") && head.contains("audio/wav"), "{head}");
    let frames = (100 * SPEAKER_SECONDS) as usize;
    assert_eq!(body.len(), 44 + frames * 4);
    assert_eq!(&body[..44], &crate::audio::wav_header(100, 2, frames as u64));
    assert_eq!(&body[body.len() - 8..], [7, 0, 0xf9, 0xff, 8, 0, 0xf8, 0xff]);
}

/// Browsers send a large message in fragments, and may ping between them.
#[test]
fn a_fragmented_message_arrives_whole() {
    let web = socket_web();
    let mut connection = Connection::new(&web);
    connection.handshake(None);
    assert!(connection.head().starts_with("HTTP/1.1 101"));
    let part = |opcode: u8, last: bool, payload: &[u8]| { let mut f = masked_frame(opcode, payload); if !last { f[0] &= 0x7f; } f };
    for f in [part(2, false, &[7, 1, 2]), part(9, true, b"still there"), part(0, false, &[3]), part(0, true, &[4, 5]), part(1, true, b"after")] { connection.socket.write_all(&f).unwrap(); }
    connection.expect_frame(10, b"still there");
    let deadline = std::time::Instant::now() + Duration::from_secs(3);
    let mut text = Vec::new();
    while text.is_empty() && std::time::Instant::now() < deadline { text = web.poll_incoming(); std::thread::sleep(Duration::from_millis(2)); }
    assert_eq!(text, ["after"]);
    assert_eq!(web.poll_incoming_bin(), [vec![7, 1, 2, 3, 4, 5]]);
    // a continuation of nothing ends the connection
    connection.socket.write_all(&part(0, true, b"x")).unwrap();
    assert_eq!(connection.socket.read(&mut [0; 8]).unwrap(), 0);
}

fn request(web: &WebServer, head: &str, body: &[u8]) -> String {
    let mut c = Connection::new(web);
    write!(c.socket, "{head} HTTP/1.1\r\nHost: localhost\r\nContent-Length: {}\r\n\r\n", body.len()).unwrap();
    c.socket.write_all(body).unwrap();
    c.head()
}

/// A malformed parameter is refused, not replaced by a default: an image goes where it was meant to.
#[test]
fn an_upload_with_a_bad_parameter_is_refused() {
    let web = socket_web();
    for bad in ["/api/firmware?offset=0xzz", "/api/firmware?offset=", "/api/firmware?offset=-1", "/api/firmware?offset=4294967295", "/api/camera?width=ten&height=1", "/api/sd"] {
        assert!(request(&web, &format!("POST {bad}"), &[0xe9, 0]).starts_with("HTTP/1.1 400"), "{bad}");
    }
    assert!(request(&web, "POST /api/firmware", &[]).starts_with("HTTP/1.1 400"));
    assert!(web.poll_incoming_bin().is_empty());
    for _ in 0..8 { assert!(request(&web, "POST /api/firmware?offset=0x10000", &[0xe9, 0]).starts_with("HTTP/1.1 200")); }
    assert!(request(&web, "POST /api/firmware", &[0xe9]).starts_with("HTTP/1.1 503"), "more than the machine has room for");
    assert_eq!(web.poll_incoming_bin()[0], [6, 0, 0, 1, 0, 0xe9, 0]);
}

/// A client that asks for a picture and never reads it holds up no one: the machine publishes on.
#[test]
fn a_client_that_does_not_read_its_picture_does_not_stop_the_machine() {
    let web = socket_web();
    let (w, h) = (2000u16, 2000u16);
    let mut f = vec![1];
    f.extend_from_slice(&w.to_le_bytes()); f.extend_from_slice(&h.to_le_bytes()); f.resize(5 + w as usize * h as usize * 2, 0);
    web.set_frame(f);
    let mut c = Connection::new(&web);
    write!(c.socket, "GET /api/screenshot.bmp HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap();
    // the answer has begun, and is larger than what the sockets hold
    c.socket.read_exact(&mut [0; 1]).unwrap();
    let (tx, rx) = mpsc::channel();
    let other = web.clone();
    std::thread::spawn(move || { other.set_state("on".into()); let _ = tx.send(()); });
    rx.recv_timeout(Duration::from_secs(2)).expect("the server's lock is held while the client is written to");
}

/// Open the socket of a serial port; what the server answers.
fn open_serial(web: &WebServer, target: &str) -> (Connection, String) {
    let mut c = Connection::new(web);
    write!(c.socket, "GET {target} HTTP/1.1\r\nHost: localhost\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n").unwrap();
    let head = c.head();
    (c, head)
}

#[test]
fn a_serial_port_s_socket_carries_bytes_and_lines_for_one_program_at_a_time() {
    let web = socket_web();
    let (first, uart) = (HostPort::default(), HostPort::default());
    web.set_ports(vec![("usb".into(), first.clone()), ("uart".into(), uart.clone())]);
    assert!(open_serial(&web, "/api/serial?port=none").1.starts_with("HTTP/1.1 404"));
    let every: Vec<u8> = (0..=255).collect();
    {
        let (mut c, head) = open_serial(&web, "/api/serial?port=uart");
        assert!(head.starts_with("HTTP/1.1 101"), "{head}");
        c.socket.write_all(&masked_frame(1, br#"{"baud":921600,"dtr":true,"rts":true}"#)).unwrap();
        c.socket.write_all(&masked_frame(1, br#"{"rts":false}"#)).unwrap();
        c.socket.write_all(&masked_frame(2, &every[..100])).unwrap();
        c.socket.write_all(&masked_frame(9, b"")).unwrap();
        c.expect_frame(10, b"");
        uart.send(every.clone());
        // 256 bytes: the frame's length takes two bytes more
        c.expect_frame(2, &every);
        let (mut second, _) = open_serial(&web, "/api/serial?port=uart");
        second.expect_frame(8, &[&1013u16.to_be_bytes()[..], b"the port is open elsewhere"].concat());
    }
    let done = [PortEvent::Open, PortEvent::Baud(921600), PortEvent::Lines { dtr: true, rts: true }, PortEvent::Lines { dtr: true, rts: false }, PortEvent::Data(every[..100].to_vec()), PortEvent::Close];
    assert_eq!(uart.take(), done);
    // without a name the first one
    drop(open_serial(&web, "/api/serial"));
    assert_eq!(first.take(), [PortEvent::Open, PortEvent::Close]);
}
