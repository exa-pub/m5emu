//! The web protocol: what the machine publishes to connected pages and what it accepts from
//! them. Everything a page can do is a message here, so the same JSON works over the
//! WebSocket and through `POST /api/command`.
//!
//! Machine → page, text frames:
//!   {"t":"hello","board":NAME,"lcd":[w,h],"version":V,"device":{...}}   on connect; `device` is the board's description of itself (`BoardModel::host_info`)
//!   {"t":"serial","src":"uart0","data":TEXT}                     console output
//!   {"t":"state",...}                                            about ten times a second (wall clock)
//!   {"t":"log","msg":TEXT,"at":MS}                               the emulator's own messages (wall clock, ms since the epoch)
//! binary frames, first byte is the type:
//!   1  display: w u16le, h u16le, RGB565 little-endian pixels
//!   2  audio:   rate u32le, channels u8, interleaved i16le samples
//!   8  reply to "get": id u32le, the bytes asked for
//!
//! Page → machine, text frames:
//!   {"t":"touch","x":X,"y":Y,"down":0|1}        first finger, panel coordinates
//!   {"t":"key","src":"uart0","data":TEXT}        bytes into a UART (uart0..2) or the USB port (usb), as typed
//!   {"t":"serial","line":TEXT}                   a line plus newline into UART0 (or `src`)
//!   {"t":"reset"}                                the board's reset button
//!   {"t":"board","cmd":{...}}                    anything the board model takes (power, sensors, card)
//!   {"t":"gpio","pin":N,"level":0|1} / {"t":"gpio","pin":N,"release":1}
//!   {"t":"adc","pin":N,"raw":0..4095}
//!   {"t":"wifi","ssid":S,"psk":P,"channel":N,"internet":true}
//!   {"t":"run","action":"pause"|"resume"}
//!   {"t":"get","what":"sd"|"flash","id":N}
//! binary frames:
//!   3  microphone: rate u32le, mono i16le samples
//!   6  flash image: offset u32le (0xffffffff = place by kind), the image; the board restarts
//!   7  storage card image
//!   9  camera picture: width u32le, height u32le, flags u8 (1 = a frame of a live stream), RGBA
//!      pixels; a zero size is followed by an image file (binary PPM, 24/32-bit BMP)
use super::*;
use crate::json::{parse_json, Json};
use crate::web::{frame, json_escape, WebServer};

fn display_message(width: u32, height: u32, pixels: &[u16]) -> Vec<u8> {
    let mut message = Vec::with_capacity(5 + pixels.len() * 2);
    message.extend_from_slice(&[1, width as u8, (width >> 8) as u8, height as u8, (height >> 8) as u8]);
    message.extend(pixels.iter().flat_map(|pixel| pixel.to_le_bytes()));
    message
}

fn serial_message(src: &str, data: &[u8]) -> String {
    format!("{{\"t\":\"serial\",\"src\":\"{}\",\"data\":\"{}\"}}", src, json_escape(&String::from_utf8_lossy(data)))
}

fn flag(j: &Json, key: &str) -> Option<bool> {
    match j.get(key)? { Json::Bool(b) => Some(*b), Json::Int(i) => Some(*i != 0), Json::Str(s) => Some(s == "1" || s == "true"), _ => None }
}

/// Minimum wall time between display frames sent to pages.
const DISPLAY_INTERVAL: std::time::Duration = std::time::Duration::from_millis(25);
/// The shortest a touch or a key press lasts, in milliseconds of emulated time.
const MIN_PRESS_MS: u64 = 60;
/// What a message presses or releases, if it does: the touch panel's first finger or a key by name.
fn press_of(message: &Json) -> Option<(String, bool)> {
    match message.get("t").and_then(Json::as_str)? {
        "touch" => Some(("touch".to_string(), flag(message, "down").unwrap_or(false))),
        "board" => {
            let cmd = message.get("cmd")?;
            if cmd.get("t").and_then(Json::as_str)? != "key" { return None; }
            Some((format!("key:{}", cmd.get("name").and_then(Json::as_str).unwrap_or_default()), flag(cmd, "down").unwrap_or(false)))
        }
        _ => None,
    }
}

/// State messages per second of wall time.
const STATE_HZ: u64 = 10;
/// Emulator log lines kept for pages that connect later.
const LOG_HISTORY: usize = 200;

impl<S: Soc> Machine<S> {
    /// A line for the UI's emulator log (also printed).
    pub fn host_log(&mut self, msg: impl Into<String>) {
        let msg = msg.into();
        eprintln!("[emu] {msg}");
        self.host.log_history.push_back((crate::host::unix_time_ms(), msg.clone()));
        if self.host.log_history.len() > LOG_HISTORY { self.host.log_history.pop_front(); }
        self.host.log.push(msg);
        if self.host.log.len() > 500 { self.host.log.drain(..250); }
    }

    /// What a page is told first, and `GET /api/device` answers.
    pub fn hello_message(&self) -> String {
        let board = self.bus.board_ref();
        let (w, h) = board.display().map_or((0, 0), |d| (d.0, d.1));
        let info = board.host_info();
        format!("{{\"t\":\"hello\",\"board\":\"{}\",\"chip\":\"{}\",\"lcd\":[{},{}],\"version\":\"{}\",\"device\":{}}}", board.name(), S::NAME, w, h,
                self.host.version, if info.is_empty() { "null" } else { &info })
    }

    /// The state message pages get ten times a second, and `GET /api/state` answers.
    pub fn state_message(&self) -> String {
        let board = self.bus.board_ref();
        let speed = self.rt.speed.map_or_else(|| "null".to_string(), |s| format!("{:.3}", s));
        format!(concat!("{{\"t\":\"state\",\"time\":{:.3},\"insns\":{},\"running\":{},\"powered\":{},\"speed\":{},\"behind\":{:.2},\"reboots\":{},\"reset_cause\":{},",
                        "\"frames\":{},\"gpio_in\":\"{:x}\",\"clients\":{},\"board\":{{{}}},\"wifi\":{{{}}}}}"),
                self.seconds(), self.insns(), !self.host.paused, self.host.powered, speed, self.rt.behind, self.reboots, self.bus.reset_cause(),
                board.display_frames(), self.bus.gpio_input(), self.web.as_ref().map_or(0, |w| w.clients()), board.host_state(), self.bus.wifi_state())
    }

    /// Publish console, display, audio and state. Called on the display cadence while the
    /// machine runs and from `host_idle` while it does not.
    pub(super) fn web_push(&mut self) {
        let Some(w) = self.web.clone() else { return };
        // the board's supply is the board's business; the front-end stops and restarts the chip
        let powered = self.bus.board_ref().powered();
        if powered != self.host.powered {
            self.host.powered = powered;
            self.host.requests.push(HostRequest::Power(powered));
            self.max_cycles = 0;
        }
        // console
        self.drain_console();
        if self.ws.uart0_sent > self.console.uart0.len() { self.ws.uart0_sent = 0; }
        if self.console.uart0.len() > self.ws.uart0_sent {
            w.send_text(&serial_message("uart0", &self.console.uart0[self.ws.uart0_sent..]));
            self.ws.uart0_sent = self.console.uart0.len();
        }
        // display: when it changed, at most one frame per interval of wall time
        let now = std::time::Instant::now();
        let version = self.bus.board_ref().display_version();
        if version != self.ws.px_sent && self.host.display_pushed_at.is_none_or(|at| now.duration_since(at) >= DISPLAY_INTERVAL) {
            if let Some((w_, h_, px, _)) = self.bus.board_ref().display() {
                let message = display_message(w_, h_, &px);
                w.send_binary(&message);
                w.set_frame(message);
                self.ws.px_sent = version;
                self.host.display_pushed_at = Some(now);
            }
        }
        // audio
        match self.bus.take_audio() {
            Some((pcm, rate, channels)) => {
                if !pcm.is_empty() && w.clients() > 0 {
                    let mut b = Vec::with_capacity(6 + pcm.len() * 2);
                    b.push(2u8); b.extend_from_slice(&rate.to_le_bytes()); b.push(channels);
                    for s in &pcm { b.extend_from_slice(&s.to_le_bytes()); }
                    w.send_binary(&b);
                }
            }
            None => {
                let (pcm, rate) = self.bus.audio();
                if pcm.len() > self.ws.audio_sent {
                    let mut b = vec![2u8]; b.extend_from_slice(&rate.to_le_bytes()); b.push(1);
                    for s in &pcm[self.ws.audio_sent..] { b.extend_from_slice(&s.to_le_bytes()); }
                    w.send_binary(&b);
                    self.ws.audio_sent = pcm.len();
                }
            }
        }
        for msg in std::mem::take(&mut self.host.log) { w.send_text(&format!("{{\"t\":\"log\",\"msg\":\"{}\",\"at\":{}}}", json_escape(&msg), crate::host::unix_time_ms())); }
        // state, on the wall clock
        let tick = (crate::host::unix_time_ms() * STATE_HZ) / 1000;
        if tick != self.host.state_pushed {
            self.host.state_pushed = tick;
            let state = self.state_message();
            w.send_text(&state);
            // what a page joining later starts from
            let info = self.hello_message();
            let mut hello = vec![frame(1, info.as_bytes())];
            w.set_info(info);
            let backlog = &self.console.uart0[self.console.uart0.len().saturating_sub(64 * 1024)..];
            hello.push(frame(1, serial_message("uart0", backlog).as_bytes()));
            for (at, msg) in &self.host.log_history { hello.push(frame(1, format!("{{\"t\":\"log\",\"msg\":\"{}\",\"at\":{at}}}", json_escape(msg)).as_bytes())); }
            if let Some((w_, h_, px, _)) = self.bus.board_ref().display() { hello.push(frame(2, &display_message(w_, h_, &px))); }
            hello.push(frame(1, state.as_bytes()));
            w.set_hello(hello);
            w.set_state(state);
        }
    }

    pub(super) fn poll_camera_input(&mut self) {
        if let Some(input) = &self.camera_input {
            let picture = input.lock().unwrap().take();
            if let Some(picture) = picture {
                if let Err(error) = self.bus.board().set_camera_picture(picture) { eprintln!("[camera] {error}"); }
            }
        }
    }

    /// Serve the host while execution is suspended (paused, powered off): input is accepted
    /// and state is published, time stands still.
    pub fn host_idle(&mut self) {
        self.web_poll_input();
        self.web_push();
    }

    fn reply_blob(w: &WebServer, id: u32, data: &[u8]) {
        let mut b = Vec::with_capacity(5 + data.len());
        b.push(8u8); b.extend_from_slice(&id.to_le_bytes()); b.extend_from_slice(data);
        w.send_binary(&b);
    }

    // Host input is accepted at run boundaries without advancing device time.
    pub(super) fn web_poll_input(&mut self) {
        self.poll_camera_input();
        let Some(w) = self.web.clone() else { return };
        // page and API input: recorded as it arrives, or, in a replay, the recorded input at its
        // cycle instead of what arrives
        let now = self.bus.cycles();
        let (mut live_bin, mut live) = (w.poll_incoming_bin(), w.poll_incoming_replies());
        if let Some(j) = &mut self.host.input {
            if j.replaying() {
                if !live.is_empty() || !live_bin.is_empty() { self.host.log.push("replaying: input from the page is ignored".into()); }
                for (_, reply) in live.drain(..) { if let Some(r) = reply { let _ = r.try_send(Err("replaying recorded input: input from the page and the API is ignored".into())); } }
                live_bin.clear();
                for e in j.due(now) {
                    if e.binary { if let Some(b) = world::net::boundary::from_hex(&e.data) { live_bin.push(b); } } else { live.push((e.data, None)); }
                }
            } else {
                for b in &live_bin { j.note(now, true, &world::net::boundary::to_hex(b)); }
                for (m, _) in &live { j.note(now, false, m); }
            }
        }
        for b in live_bin {
            match b.first() {
                Some(3) if b.len() >= 5 => {
                    let rate = u32::from_le_bytes([b[1], b[2], b[3], b[4]]);
                    let samples: Vec<i16> = b[5..].chunks_exact(2).map(|s| i16::from_le_bytes([s[0], s[1]])).collect();
                    self.bus.mic_input(rate, &samples);
                }
                Some(6) if b.len() > 5 => {
                    let offset = u32::from_le_bytes([b[1], b[2], b[3], b[4]]);
                    self.host.requests.push(HostRequest::Flash { offset: (offset != u32::MAX).then_some(offset), data: b[5..].to_vec() });
                    self.max_cycles = 0;
                }
                // a camera picture: width, height, live flag, RGBA (or a zero size and an image file)
                Some(9) => if let Err(e) = self.bus.board().host_blob("camera", b[1..].to_vec()) { self.host_log(format!("camera: {e}")) },
                Some(7) => match self.bus.board().host_blob("sd", b[1..].to_vec()) {
                    Ok(()) => self.host_log(format!("storage card image loaded: {} bytes", b.len() - 1)),
                    Err(e) => self.host_log(format!("storage card: {e}")),
                },
                _ => {}
            }
        }
        // releases that were held back until their press had lasted long enough, then what has arrived
        let (due, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.ws.held).into_iter().partition(|(at, _)| *at <= now);
        self.ws.held = later;
        let mut messages: Vec<(String, Option<crate::web::Reply>)> = due.into_iter().map(|(_, m)| (m, None)).collect();
        messages.extend(live);
        for (m, reply) in messages {
            let result = self.apply_message(&w, &m, now);
            match &result {
                Ok(Some(done)) => self.host_log(done.clone()),
                Err(e) => self.host_log(e.clone()),
                Ok(None) => {}
            }
            if let Some(r) = reply { let _ = r.try_send(result.map(|_| ())); }
        }
    }

    /// Apply one message from a page, the API or a replay: what to log when it did something
    /// worth a line, or why it was not applied.
    fn apply_message(&mut self, w: &WebServer, m: &str, now: u64) -> Result<Option<String>, String> {
        let message = parse_json(m).map_err(|_| format!("unparseable message: {}", m.chars().take(80).collect::<String>()))?;
        // A press lasts at least MIN_PRESS_MS of the device's time. A mouse click is shorter than a
        // finger's tap, and when the emulator runs slower than real time it shrinks further in
        // device time, to where firmware that polls its inputs never sees it.
        if let Some((what, down)) = press_of(&message) {
            if down { self.ws.pressed.entry(what).or_insert(now); }
            else if let Some(at) = self.ws.pressed.get(&what).copied() {
                let earliest = at + S::CPU_HZ * MIN_PRESS_MS / 1000;
                if now < earliest { self.ws.held.push((earliest, m.to_string())); return Ok(None); }
                self.ws.pressed.remove(&what);
            }
        }
        let text = |key: &str| message.get(key).and_then(Json::scalar_text);
        let number = |key: &str| message.get(key).and_then(Json::as_i64);
        match text("t").unwrap_or_default().as_str() {
            "touch" => {
                let (x, y) = (number("x").unwrap_or(0).clamp(0, 0xffff) as u16, number("y").unwrap_or(0).clamp(0, 0xffff) as u16);
                self.bus.touch_input(x, y, flag(&message, "down").unwrap_or(false));
            }
            // a line with its newline, or `key`: bytes exactly as typed (a terminal on the console)
            "serial" | "key" => {
                let data = if message.get("data").is_some() { text("data").unwrap_or_default() } else { format!("{}\n", text("line").unwrap_or_default()) };
                match text("src").as_deref() {
                    Some("usb") => self.bus.serial_input(data.as_bytes()),
                    Some("uart1") => self.bus.uart_input(1, data.as_bytes()),
                    Some("uart2") => self.bus.uart_input(2, data.as_bytes()),
                    _ => self.bus.uart_input(0, data.as_bytes()),
                }
            }
            "reset" => {
                self.button_reset = true;
                self.bus.request_reset(esp_periph::RST_POWERON);
                *self.bus.irq_dirty() = true;
                if self.host.paused { self.host.requests.push(HostRequest::Resume); }
            }
            "board" => {
                let cmd = message.get("cmd").ok_or("board message without cmd")?;
                let cmd = self.confine_paths(cmd)?;
                let r = self.bus.board_command(&cmd).map_err(|e| format!("board: {e}"));
                *self.bus.irq_dirty() = true;
                r?;
            }
            "gpio" => {
                let pin = number("pin").unwrap_or(-1);
                if !(0..64).contains(&pin) { return Err(format!("gpio: no pin {pin}")); }
                if flag(&message, "release").unwrap_or(false) { self.bus.gpio_release_input(pin as u8); }
                else { self.bus.gpio_set_input(pin as u8, flag(&message, "level").unwrap_or(false)); }
                *self.bus.irq_dirty() = true;
            }
            "adc" => {
                let (pin, raw) = (number("pin").unwrap_or(-1), number("raw").unwrap_or(-1));
                if !(0..64).contains(&pin) || !(0..4096).contains(&raw) || !self.bus.adc_set_raw(pin as u8, raw as u16) { return Err(format!("adc: pin {pin} raw {raw} not accepted")); }
            }
            "world" => {
                let cmd = text("cmd").ok_or("world message without cmd")?;
                return self.world_command(&cmd).map(|done| Some(format!("world: {done}"))).map_err(|e| format!("world: {e}"));
            }
            "wifi" => {
                let mut cfg = world::wifi::ApConfig { ssid: text("ssid").unwrap_or_else(|| "M5EMU".into()), bssid: [0x02, 0x4d, 0x35, 0x45, 0x4d, 0x01], channel: number("channel").unwrap_or(6).clamp(1, 13) as u8, psk: None,
                                                      rssi_dbm: world::wifi::DEFAULT_RSSI_DBM, rate: world::wifi::DEFAULT_RATE, mcs: world::wifi::DEFAULT_MCS,
                                                      profile: Default::default() };
                if let Some(name) = text("profile") {
                    cfg.profile = world::wifi::profile::Profile::by_name(&name).ok_or_else(|| format!("wifi: no access point profile {name:?}"))?;
                }
                if let Some(psk) = text("psk").filter(|p| !p.is_empty()) {
                    if psk.len() < 8 || psk.len() > 63 { return Err("wifi: a WPA2 passphrase has 8 to 63 characters".into()); }
                    cfg.psk = Some(psk);
                }
                let nat = flag(&message, "internet").unwrap_or(true).then(|| world::net::nat::Nat::new(false));
                let summary = format!("wifi: access point \"{}\" on channel {}, {}, {}", cfg.ssid, cfg.channel, if cfg.psk.is_some() { "WPA2-PSK" } else { "open" }, if nat.is_some() { "internet through the host" } else { "isolated" });
                self.bus.attach_wifi(cfg, nat).map_err(|e| format!("wifi: {e}"))?;
                return Ok(Some(summary));
            }
            "run" => match text("action").as_deref() {
                Some("pause") => { self.host.requests.push(HostRequest::Pause); self.max_cycles = 0; }
                Some("resume") => self.host.requests.push(HostRequest::Resume),
                other => return Err(format!("run: unknown action {:?}", other.unwrap_or(""))),
            },
            "get" => {
                let id = number("id").unwrap_or(0) as u32;
                match text("what").as_deref() {
                    Some("flash") => Self::reply_blob(w, id, self.bus.flash_image()),
                    Some(kind) => match self.bus.board().host_blob_get(kind) { Some(data) => Self::reply_blob(w, id, &data), None => return Err(format!("get: nothing called {kind:?}")) },
                    None => {}
                }
            }
            other => return Err(format!("unknown message type {other:?}")),
        }
        Ok(None)
    }

    /// A board command from a page or the API names files on the emulator's host only inside
    /// the directory the user gave (`--files`): its `path` is taken relative to that directory,
    /// resolved (links followed), and refused when it leads outside. Without the option no path
    /// is accepted from there. Paths in `--sd` and `--script` are the user's own and are not
    /// confined.
    fn confine_paths(&self, cmd: &Json) -> Result<Json, String> {
        let Json::Obj(members) = cmd else { return Ok(cmd.clone()) };
        let Some(path) = cmd.get("path") else { return Ok(cmd.clone()) };
        let path = path.as_str().ok_or("board: path must be a string")?;
        let dir = self.host.files.as_ref().ok_or("board: a path from the page or the API needs --files DIR, the directory such files may come from")?;
        let resolved = crate::host::confine(dir, path)?;
        let resolved = resolved.to_str().ok_or("board: the path is not valid UTF-8")?.to_string();
        Ok(Json::Obj(members.iter().map(|(k, v)| (k.clone(), if k == "path" { Json::Str(resolved.clone()) } else { v.clone() })).collect()))
    }
}
