//! Himax HX6538 (WiseEye2) running Seeed's SSCMA firmware, modelled at the protocol the ESP32-S3
//! speaks with it over SPI — the SenseCAP Watcher's `sscma_client` — not as a processor. Its
//! camera (an OV5647 on its own MIPI port) and its neural networks are not modelled.
//!
//! The transport (`sscma_client_io_spi.c` L22-36): every packet is 256 bytes, a header of feature
//! 10h, a command and a big-endian length, the payload, FFh FFh. WRITE (02h) carries command text;
//! AVAILABLE (03h) is followed by a two-byte read of how many reply bytes wait (FFFFh reads as 0);
//! READ (01h, length n) by a read of n of them; RESET (06h) drops what waits. SYNC is high while
//! reply bytes wait: the client asks for them only then (`client_io_spi_available`, L448-466).
//!
//! The protocol on top (`sscma_client_commands.h`, `sscma_client_ops.c`): commands are lines
//! `AT+NAME?`, `AT+NAME=args` ending in CR LF; the chip answers with JSON lines framed `\r{…}\n`:
//! `{"type": 0, "name": <the command after AT+, up to = or the line end>, "code": 0, "data": …}`.
//! The shapes follow what the client parses and what SSCMA's AT server prints on the XIAO
//! ESP32-S3 (the same firmware family, run in m5emu): ID? and NAME? answer strings, VER? an
//! object with `at_api`, `software`, `hardware`, MODEL? `{"id", "type", "address", "size"}`,
//! INFO? `{"crc16_maxim", "info"}` with no model information, SENSOR=… and SENSOR? the sensor,
//! INVOKE=… and SAMPLE=… code 0 and then an event of the same name with no results. A command it
//! does not know answers code 3 (`CMD_EINVAL`) as a log. After its reset ends (and with power) it
//! sends the event INIT@STAT, which the client takes as the chip being ready.
//!
//! Guesses: the ID, name and version strings; INIT@STAT's data; the delay from reset to ready
//! (100 ms); an INVOKE event carries no boxes, classes, points or image.
use crate::SpiDevice;
use std::collections::VecDeque;

pub const FEATURE_TRANSPORT: u8 = 0x10;
const CMD_READ: u8 = 0x01;
const CMD_WRITE: u8 = 0x02;
const CMD_AVAILABLE: u8 = 0x03;
const CMD_RESET: u8 = 0x06;
/// From the end of reset to INIT@STAT, ns.
pub const BOOT_NS: u64 = 100_000_000;

#[derive(Clone, Copy, PartialEq, Debug, emu_snap::Snap)]
enum Next { Nothing, Available, Read(usize) }

#[derive(emu_snap::Snap)]
pub struct Hx6538 {
    /// the bytes of the packet being shifted in
    packet: Vec<u8>,
    next: Next,
    /// reply bytes waiting for the host
    out: VecDeque<u8>,
    /// command text up to the line end
    line: Vec<u8>,
    in_reset: bool,
    powered: bool,
    /// when INIT@STAT is due, ns
    ready_at: Option<u64>,
    now: u64,
    sensor: (i32, i32, i32),
    model: i32,
    boots: u32,
    pub commands: Vec<String>,
}
impl Default for Hx6538 { fn default() -> Self { Self::new() } }

impl Hx6538 {
    pub fn new() -> Self {
        Hx6538 { packet: Vec::new(), next: Next::Nothing, out: VecDeque::new(), line: Vec::new(), in_reset: false, powered: true,
                 ready_at: Some(BOOT_NS), now: 0, sensor: (1, 0, 0), model: 1, boots: 0, commands: Vec::new() }
    }
    /// The reset line is asserted (low on the Watcher).
    pub fn set_reset(&mut self, asserted: bool) {
        if asserted && !self.in_reset { self.out.clear(); self.line.clear(); self.next = Next::Nothing; self.ready_at = None; }
        if !asserted && self.in_reset && self.powered { self.ready_at = Some(self.now + BOOT_NS); }
        self.in_reset = asserted;
    }
    pub fn set_powered(&mut self, on: bool) {
        if !on { self.out.clear(); self.ready_at = None; } else if !self.powered && !self.in_reset { self.ready_at = Some(self.now + BOOT_NS); }
        self.powered = on;
    }
    /// The SYNC line: high while reply bytes wait for the host.
    pub fn data_ready(&self) -> bool { !self.out.is_empty() }
    fn alive(&self) -> bool { self.powered && !self.in_reset && self.ready_at.is_none() }
    fn send(&mut self, json: String) { self.out.extend(b"\r"); self.out.extend(json.into_bytes()); self.out.extend(b"\n"); }
    fn reply(&mut self, name: &str, code: i32, data: &str) { self.send(format!("{{\"type\": 0, \"name\": \"{name}\", \"code\": {code}, \"data\": {data}}}")); }
    fn event(&mut self, name: &str, data: &str) { self.send(format!("{{\"type\": 1, \"name\": \"{name}\", \"code\": 0, \"data\": {data}}}")); }
    fn sensor_json(&self) -> String {
        let (id, opt, on) = self.sensor;
        format!("{{\"sensor\": {{\"id\": {id}, \"type\": 1, \"state\": {on}, \"opt_id\": {opt}, \"opt_detail\": \"640x480 Auto\"}}}}")
    }
    fn command(&mut self, line: &str) {
        self.commands.push(line.to_string());
        let Some(body) = line.strip_prefix("AT+") else { return };
        let (name, args) = match body.split_once('=') { Some((n, a)) => (n, Some(a)), None => (body, None) };
        let ints: Vec<i32> = args.unwrap_or("").split(',').filter_map(|a| a.trim().parse().ok()).collect();
        match name {
            "ID?" => self.reply(name, 0, "\"69691905\""),
            "NAME?" => self.reply(name, 0, "\"SenseCAP Watcher WE2 (m5emu)\""),
            "VER?" => self.reply(name, 0, "{\"at_api\": \"v0\", \"software\": \"2024.08.01\", \"hardware\": \"1\"}"),
            "STAT?" => self.reply(name, 0, &format!("{{\"boot_count\": {}, \"is_ready\": 1}}", self.boots)),
            "INFO?" => self.reply(name, 0, "{\"crc16_maxim\": 65535, \"info\": \"\"}"),
            "MODEL" => { if let Some(&m) = ints.first() { self.model = m; } let d = format!("{{\"model\": {{\"id\": {}, \"type\": 0, \"address\": 4194304, \"size\": 0}}}}", self.model); self.reply(name, 0, &d) }
            "MODEL?" => { let d = format!("{{\"id\": {}, \"type\": 0, \"address\": 4194304, \"size\": 0}}", self.model); self.reply(name, 0, &d) }
            "MODELS?" => { let d = format!("[{{\"id\": {}, \"type\": 0, \"address\": 4194304, \"size\": 0}}]", self.model); self.reply(name, 0, &d) }
            "SENSOR" => {
                if let [id, opt, on, ..] = ints[..] { self.sensor = (id, opt, on); }
                let d = self.sensor_json();
                self.reply(name, 0, &d)
            }
            "SENSOR?" => { let d = self.sensor_json(); self.reply(name, 0, &d) }
            "SENSORS?" => { let d = format!("[{}]", &self.sensor_json()[11..self.sensor_json().len() - 1]); self.reply(name, 0, &d) }
            "INVOKE" | "SAMPLE" => {
                let d = format!("{{\"model\": {}, \"algorithm\": 0, \"sensor\": {}}}", self.model, self.sensor.0);
                self.reply(name, 0, &d);
                self.event(name, "{\"count\": 1, \"perf\": [0, 0, 0], \"boxes\": [], \"resolution\": [640, 480]}");
            }
            "BREAK" | "RST" | "TSCORE" | "TIOU" | "ACTION" | "LED" | "TSCORE?" | "TIOU?" | "ALGOS?" => self.reply(name, 0, "\"\""),
            _ => self.send(format!("{{\"type\": 2, \"name\": \"AT\", \"code\": 3, \"data\": \"{name}\"}}")),
        }
    }
    fn take_text(&mut self, bytes: &[u8]) {
        for &b in bytes {
            if b == b'\n' || b == b'\r' {
                if !self.line.is_empty() { let l = String::from_utf8_lossy(&std::mem::take(&mut self.line)).to_string(); self.command(&l); }
            } else { self.line.push(b); }
        }
    }
    /// A whole packet has come in.
    fn packet_done(&mut self) {
        let p = std::mem::take(&mut self.packet);
        if p.len() < 4 || p[0] != FEATURE_TRANSPORT || !self.alive() { return; }
        let len = (p[2] as usize) << 8 | p[3] as usize;
        match p[1] {
            CMD_WRITE => { let end = (4 + len).min(p.len()); self.take_text(&p[4..end]); self.next = Next::Nothing; }
            CMD_AVAILABLE => self.next = Next::Available,
            CMD_READ => self.next = Next::Read(len),
            CMD_RESET => { self.out.clear(); self.line.clear(); self.next = Next::Nothing; }
            _ => {}
        }
    }
    fn read(&mut self, n: usize) -> Vec<u8> {
        match self.next {
            Next::Available => {
                let avail = self.out.len().min(4095) as u16;
                let mut v = avail.to_be_bytes().to_vec();
                v.resize(n, 0xff);
                v
            }
            Next::Read(len) => {
                let take = n.min(len).min(self.out.len());
                let mut v: Vec<u8> = self.out.drain(..take).collect();
                v.resize(n, 0);
                self.next = Next::Read(len.saturating_sub(n));
                v
            }
            Next::Nothing => vec![0xff; n],
        }
    }
}

impl SpiDevice for Hx6538 {
    fn transfer(&mut self, tx: &[u8], rx_len: usize, full_duplex: bool) -> Vec<u8> {
        // a packet is all FFh-padded host bytes; a read clocks out zeros (no tx data)
        let reading = tx.iter().all(|&b| b == 0) && rx_len > 0 && self.packet.is_empty();
        if reading { return self.read(rx_len); }
        self.packet.extend_from_slice(tx);
        if full_duplex { vec![0xff; rx_len] } else { self.read(rx_len) }
    }
    fn deselect(&mut self) { if !self.packet.is_empty() { self.packet_done(); } }
    fn next_change(&self) -> Option<u64> { self.ready_at.filter(|_| self.powered && !self.in_reset) }
    fn advance(&mut self, now: u64) {
        self.now = now;
        if let Some(t) = self.ready_at {
            if now >= t && self.powered && !self.in_reset {
                self.ready_at = None;
                self.boots += 1;
                let d = format!("{{\"boot_count\": {}, \"is_ready\": 1}}", self.boots);
                self.event("INIT@STAT", &d);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packet(cmd: u8, payload: &[u8]) -> Vec<u8> {
        let mut p = vec![FEATURE_TRANSPORT, cmd, (payload.len() >> 8) as u8, payload.len() as u8];
        p.extend_from_slice(payload);
        p.extend([0xff, 0xff]);
        p.resize(256, 0);
        p
    }
    fn send(h: &mut Hx6538, cmd: u8, payload: &[u8]) { h.transfer(&packet(cmd, payload), 0, false); h.deselect(); }
    fn available(h: &mut Hx6538) -> usize { send(h, CMD_AVAILABLE, &[]); let v = h.transfer(&[], 2, false); h.deselect(); (v[0] as usize) << 8 | v[1] as usize }
    fn read_all(h: &mut Hx6538) -> String {
        let n = available(h);
        let mut hdr = vec![FEATURE_TRANSPORT, CMD_READ, (n >> 8) as u8, n as u8, 0xff, 0xff];
        hdr.resize(256, 0);
        h.transfer(&hdr, 0, false); h.deselect();
        let v = h.transfer(&[], n, false); h.deselect();
        String::from_utf8(v).unwrap()
    }

    /// sscma_client: wait for INIT@STAT, then AT+ID? as xiaozhi's keepalive check asks it.
    #[test]
    fn the_client_sees_init_and_an_id() {
        let mut h = Hx6538::new();
        h.set_reset(true);
        h.set_reset(false);
        h.advance(BOOT_NS);
        assert!(read_all(&mut h).contains("\"name\": \"INIT@STAT\""));
        send(&mut h, CMD_WRITE, b"AT+ID?\r\n");
        let r = read_all(&mut h);
        assert!(r.starts_with("\r{") && r.ends_with("}\n"), "{r:?}");
        assert!(r.contains("\"name\": \"ID?\", \"code\": 0"));
    }

    #[test]
    fn set_sensor_and_invoke_answer_and_send_an_event() {
        let mut h = Hx6538::new();
        h.advance(BOOT_NS);
        read_all(&mut h);
        send(&mut h, CMD_WRITE, b"AT+SENSOR=1,3,1\r\n");
        assert!(read_all(&mut h).contains("\"opt_id\": 3"));
        send(&mut h, CMD_WRITE, b"AT+INVOKE=1,0,1\r\n");
        let r = read_all(&mut h);
        assert!(r.contains("\"type\": 0, \"name\": \"INVOKE\"") && r.contains("\"type\": 1, \"name\": \"INVOKE\""));
    }

    #[test]
    fn in_reset_it_takes_nothing() {
        let mut h = Hx6538::new();
        h.set_reset(true);
        h.advance(BOOT_NS * 2);
        send(&mut h, CMD_WRITE, b"AT+ID?\r\n");
        assert_eq!(available(&mut h), 0xffff, "MISO idles high: the client reads FFFFh as nothing waiting");
    }
}
