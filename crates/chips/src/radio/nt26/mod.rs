//! The NT26K LTE Cat.1 module as 78/uart-eth-modem drives it: a framed UART at 3 Mbit/s that
//! carries both AT commands and Ethernet frames, with a two-wire sleep handshake (MRDY from the
//! SoC, SRDY from the module). The module is the SoC's router to the operator's network: the
//! Ethernet frames it carries go to a `VirtualNet` of its own (DHCP, DNS, the world's endpoints
//! and, when the emulator gives it one, a NAT to the host).
//!
//! Everything here is read off the master's side, 78/uart-eth-modem 0.7.2 ([uart_eth_modem.h],
//! [transport], [control], [WORKING_PRINCIPLE.md]):
//! - a frame is a 4-byte header — payload length (12 bits), a sequence number (4 bits), the type
//!   (0 Ethernet, 1 AT), a continue and a flow-control bit, and the checksum
//!   `((sum >> 8) ^ sum ^ 0x03) & 0xff` of the first three bytes — then the payload;
//! - an AT command goes as one AT frame ending in CR; the answer comes as one AT frame whose
//!   text holds the result lines and the final `OK` or `ERROR`, each line as `\r\n<line>\r\n`
//!   (the driver reads `\r\n+CGSN: "<imei>`, `\r\n+ECICCID: <iccid>`, `\r\n<revision>`,
//!   `\r\n<imsi>`, `+CEREG: <n>,<stat>,"<tac>","<ci>",<act>`, `+ECNETDEVCTL: <a>,<b>,<c>,<state>`,
//!   `+ECNETCFG: "nat",1`, `+CPIN: READY`);
//! - the data device starts with `AT+ECNETDEVCTL=2,1,1` and the handshake Ethernet frame
//!   `53 50 49 43 02 04 0C 00 00 00 00 00`, which the module answers with `53 50 49 43 01 80`;
//! - MRDY low: the SoC is awake and receiving (it starts its receive DMA before it drives it
//!   low), high: it may sleep. SRDY low: the module is busy or has something to send, high: it
//!   is idle. After each whole frame it takes the module raises SRDY for 50 µs, the master's
//!   acknowledgement (it waits up to 100 ms for that edge and only warns without it).
//!
//! Guesses (no NT26 AT manual is public; listed in the README): the module is already set up as
//! the driver leaves it (NAT mode, 3 Mbit/s), so the first probe at 3 Mbit/s answers; it answers
//! 1 ms after a command; it is registered at once (CSQ 25, "CHINA MOBILE"); the revision, IMEI,
//! IMSI and ICCID are made up; `AT+ECNETDEVCTL?` reports `2,1,1,<state>`; frames it sends wait
//! for MRDY low, and it pulls SRDY low while it has any; the network is the world's (10.0.2.x),
//! not the module's 192.168.10.x.
//!
//! [uart_eth_modem.h]: https://github.com/78/uart-eth-modem/blob/f34953c9090ce934351143e00d49261a602c3c52/include/uart_eth_modem.h#L330-L392
//! [transport]: https://github.com/78/uart-eth-modem/blob/f34953c9090ce934351143e00d49261a602c3c52/src/uart_eth_modem_transport.cc
//! [control]: https://github.com/78/uart-eth-modem/blob/f34953c9090ce934351143e00d49261a602c3c52/src/uart_eth_modem_control.cc
//! [WORKING_PRINCIPLE.md]: https://github.com/78/uart-eth-modem/blob/f34953c9090ce934351143e00d49261a602c3c52/WORKING_PRINCIPLE.md
use super::{TxLine, UartPart};
use std::collections::VecDeque;
use world::net::VirtualNet;

/// Made-up identities (no NT26 log was found): a revision that starts as esp-ml307 expects of
/// an NT26K ("NT26K"), an IMEI with its Luhn digit, an IMSI and an ICCID.
pub const REVISION: &str = "NT26K-M5EMU-0001";
pub const IMEI: &str = "860000000000017";
pub const IMSI: &str = "460000000000001";
pub const ICCID: &str = "89860000000000000001";
pub const OPERATOR: &str = "CHINA MOBILE";
/// The rate the driver is configured with (Nt26Board: `.baud_rate = 3000000`).
pub const BAUD: u32 = 3_000_000;
/// The handshake the data device answers (uart_eth_modem.h L606-L609).
pub const HANDSHAKE_REQUEST: [u8; 12] = [0x53, 0x50, 0x49, 0x43, 0x02, 0x04, 0x0C, 0x00, 0x00, 0x00, 0x00, 0x00];
pub const HANDSHAKE_ACK: [u8; 6] = [0x53, 0x50, 0x49, 0x43, 0x01, 0x80];
const ANSWER_US: u64 = 1_000;
const ACK_PULSE_US: u64 = 50;
const POLL_US: u64 = 1_000;
const MAX_PAYLOAD: usize = 1596;
const TYPE_ETHERNET: u8 = 0;
const TYPE_AT: u8 = 1;

fn checksum(h: &[u8]) -> u8 { let sum = h[0] as u32 + h[1] as u32 + h[2] as u32; ((sum >> 8) ^ sum ^ 0x03) as u8 }

#[derive(emu_snap::Snap)]
pub struct Nt26 {
    powered: bool,
    /// what came of the frame being received
    rx: Vec<u8>,
    tx: TxLine,
    /// frames waiting for MRDY low: (when they are ready, the bytes)
    pending: VecDeque<(u64, Vec<u8>)>,
    seq: u8,
    mrdy_low: bool,
    /// SRDY as last reported, and the changes not reported yet
    srdy: bool,
    srdy_changes: Vec<(&'static str, bool, u64)>,
    reported_initial: bool,
    net: VirtualNet,
    netdev_up: bool,
    cereg: u8,
    cfun: u8,
    last_poll_us: u64,
    now_us: u64,
    debug: bool,
    pub frames_in: u64,
    pub frames_out: u64,
    pub commands: u64,
}
impl Default for Nt26 { fn default() -> Self { Self::new() } }

impl Nt26 {
    pub fn new() -> Self {
        Nt26 { powered: true, rx: Vec::new(), tx: TxLine::default(), pending: VecDeque::new(), seq: 0, mrdy_low: false, srdy: true, srdy_changes: Vec::new(),
               reported_initial: false, net: VirtualNet::new(false), netdev_up: false, cereg: 0, cfun: 1, last_poll_us: 0, now_us: 0, debug: false,
               frames_in: 0, frames_out: 0, commands: 0 }
    }
    fn frame(&mut self, kind: u8, payload: &[u8], at_us: u64) {
        for (i, chunk) in payload.chunks(MAX_PAYLOAD).enumerate() {
            let more = (i + 1) * MAX_PAYLOAD < payload.len();
            let len = chunk.len();
            let mut f = vec![len as u8, (self.seq << 4) | ((len >> 8) as u8 & 0x0f), (kind << 2) | (more as u8) << 1, 0];
            f[3] = checksum(&f);
            f.extend_from_slice(chunk);
            self.seq = (self.seq + 1) & 0x0f;
            self.pending.push_back((at_us, f));
        }
        self.update_srdy(at_us);
    }
    fn at_answer(&mut self, lines: &[String], ok: bool) {
        let mut t = String::new();
        for l in lines { t.push_str("\r\n"); t.push_str(l); t.push_str("\r\n"); }
        t.push_str(if ok { "\r\nOK\r\n" } else { "\r\nERROR\r\n" });
        if self.debug { eprintln!("[nt26] << {}", t.trim().replace("\r\n", " | ")); }
        let at = self.now_us + ANSWER_US;
        self.frame(TYPE_AT, t.as_bytes(), at);
    }
    fn registered(&self) -> bool { self.powered && self.cfun == 1 }
    fn cereg_line(&self) -> String {
        let stat = if self.registered() { 1 } else { 0 };
        format!("+CEREG: {},{stat},\"5A0B\",\"0C3B2D01\",7", self.cereg)
    }

    fn command(&mut self, text: &str) {
        let cmd = text.trim_matches(|c| c == '\r' || c == '\n' || c == ' ');
        self.commands += 1;
        if self.debug { eprintln!("[nt26] >> {cmd}"); }
        let upper = cmd.to_ascii_uppercase();
        let Some(rest) = upper.strip_prefix("AT") else { self.at_answer(&[], false); return };
        let (name, query, arg) = match rest.find('=') {
            Some(i) => (rest[..i].to_string(), false, cmd[2 + i + 1..].to_string()),
            None => match rest.strip_suffix('?') { Some(n) => (n.to_string(), true, String::new()), None => (rest.to_string(), false, String::new()) },
        };
        let reg = self.registered();
        match (name.as_str(), query) {
            ("", _) => self.at_answer(&[], true),
            ("+ECNETCFG", true) => self.at_answer(&["+ECNETCFG: \"nat\",1,\"192.168.10.2\"".into()], true),
            ("+ECNETCFG", false) | ("+ECPCFG", false) | ("+XJCFG", false) | ("+ECSCLKEX", false) | ("+CGDCONT", false) => self.at_answer(&[], true),
            ("+ECRST", _) => {
                self.at_answer(&[], true);
                self.netdev_up = false; self.cereg = 0; self.cfun = 1;
                let at = self.now_us + 1_000_000;
                self.frame(TYPE_AT, b"\r\nECRDY\r\n", at);
            }
            ("+CFUN", true) => { let f = self.cfun; self.at_answer(&[format!("+CFUN: {f}")], true) }
            ("+CFUN", false) => match arg.trim().parse::<u8>() {
                Ok(f @ (0 | 1 | 4)) => { self.cfun = f; if f != 1 { self.netdev_up = false; } self.at_answer(&[], true) }
                _ => self.at_answer(&[], false),
            },
            ("+CPIN", true) => self.at_answer(&["+CPIN: READY".into()], true),
            ("+CGSN", _) => self.at_answer(&[format!("+CGSN: \"{IMEI}\"")], true),
            ("+ECICCID", _) => self.at_answer(&[format!("+ECICCID: {ICCID}")], true),
            ("+CGMR", _) => self.at_answer(&[REVISION.into()], true),
            ("+CIMI", _) => self.at_answer(&[IMSI.into()], true),
            ("+CGDCONT", true) => self.at_answer(&["+CGDCONT: 1,\"IP\",\"\"".into()], true),
            ("+CEREG", false) => match arg.trim().parse::<u8>() { Ok(n) if n <= 5 => { self.cereg = n; self.at_answer(&[], true) } _ => self.at_answer(&[], false) },
            ("+CEREG", true) => { let l = self.cereg_line(); self.at_answer(&[l], true) }
            ("+COPS", true) => self.at_answer(&[if reg { format!("+COPS: 0,0,\"{OPERATOR}\",7") } else { "+COPS: 0".into() }], true),
            ("+CSQ", _) => self.at_answer(&[format!("+CSQ: {},99", if reg { 25 } else { 99 })], true),
            ("+ECNETDEVCTL", true) => { let s = self.netdev_up as u8; self.at_answer(&[format!("+ECNETDEVCTL: 2,1,1,{s}")], true) }
            ("+ECNETDEVCTL", false) => {
                if reg { self.at_answer(&[], true) } else { self.at_answer(&[], false) }
            }
            _ => self.at_answer(&[], false),
        }
    }

    fn ethernet(&mut self, data: &[u8]) {
        if data.len() >= HANDSHAKE_REQUEST.len() && data[..HANDSHAKE_REQUEST.len()] == HANDSHAKE_REQUEST {
            if self.registered() {
                self.netdev_up = true;
                if self.debug { eprintln!("[nt26] data device up"); }
                let at = self.now_us + ANSWER_US;
                self.frame(TYPE_ETHERNET, &HANDSHAKE_ACK, at);
            }
            return;
        }
        if !self.netdev_up { return; }
        let now = self.now_us;
        for reply in self.net.handle(data, now) { self.frame(TYPE_ETHERNET, &reply, now); }
    }

    /// A whole frame from the SoC.
    fn frame_in(&mut self, kind: u8, payload: Vec<u8>) {
        self.frames_in += 1;
        // the acknowledgement: SRDY high for 50 µs
        let now = self.now_us;
        if !self.srdy { self.srdy_changes.push(("srdy", true, now)); self.srdy_changes.push(("srdy", false, now + ACK_PULSE_US)); }
        match kind {
            TYPE_AT => { let t = String::from_utf8_lossy(&payload).into_owned(); self.command(&t); }
            TYPE_ETHERNET => self.ethernet(&payload),
            _ => {}
        }
    }

    /// SRDY is low while the SoC is awake or the module has a frame for it.
    fn update_srdy(&mut self, at_us: u64) {
        let low = self.powered && (self.mrdy_low || !self.pending.is_empty() || !self.tx.is_empty());
        if self.srdy == low { self.srdy = !low; self.srdy_changes.push(("srdy", !low, at_us)); }
    }

    /// Frames go out once MRDY says the SoC receives.
    fn release(&mut self, now_us: u64) {
        while self.mrdy_low && self.pending.front().is_some_and(|f| f.0 <= now_us) {
            let (_, f) = self.pending.pop_front().unwrap();
            self.frames_out += 1;
            self.tx.send(now_us, BAUD, &f);
        }
    }
}

impl UartPart for Nt26 {
    fn line_names(&self) -> &'static [(&'static str, bool)] { &[("mrdy", false), ("srdy", true)] }
    fn receive(&mut self, byte: u8, baud: Option<u32>, now_us: u64) {
        self.now_us = now_us;
        if !self.powered { return; }
        let Some(b) = baud else { return };
        if b.abs_diff(BAUD) as u64 * 100 > BAUD as u64 * 3 { self.rx.clear(); return; }
        self.rx.push(byte);
        if self.rx.len() == 4 && checksum(&self.rx) != self.rx[3] { self.rx.remove(0); return; }
        if self.rx.len() >= 4 {
            let len = self.rx[0] as usize | ((self.rx[1] as usize & 0x0f) << 8);
            if self.rx.len() == 4 + len {
                let kind = (self.rx[2] >> 2) & 3;
                let payload = self.rx.split_off(4);
                self.rx.clear();
                self.frame_in(kind, payload);
            }
        }
    }
    fn transmit(&mut self, now_us: u64) -> Option<(u32, Vec<u8>)> {
        self.now_us = now_us;
        if self.powered && self.netdev_up && now_us >= self.last_poll_us + POLL_US {
            self.last_poll_us = now_us;
            for f in self.net.poll(now_us) { self.frame(TYPE_ETHERNET, &f, now_us); }
        }
        self.release(now_us);
        let out = self.tx.due(now_us);
        self.update_srdy(now_us);
        out
    }
    fn set_powered(&mut self, on: bool, now_us: u64) {
        if on == self.powered { return; }
        self.now_us = now_us;
        self.powered = on;
        self.rx.clear(); self.pending.clear(); self.tx.clear();
        self.netdev_up = false; self.cereg = 0; self.cfun = 1;
        self.update_srdy(now_us);
    }
    fn line_in(&mut self, name: &'static str, level: bool, now_us: u64) {
        if name != "mrdy" { return; }
        self.now_us = now_us;
        self.mrdy_low = !level;
        self.release(now_us);
        self.update_srdy(now_us);
    }
    fn lines_out(&mut self, _now_us: u64) -> Vec<(&'static str, bool, u64)> {
        if !self.reported_initial { self.reported_initial = true; self.srdy_changes.insert(0, ("srdy", self.srdy, 0)); }
        std::mem::take(&mut self.srdy_changes)
    }
    fn network(&mut self) -> Option<&mut VirtualNet> { Some(&mut self.net) }
    fn set_debug(&mut self, on: bool) { self.debug = on; }
    fn summary(&self) -> String {
        format!("NT26K: {} AT commands, {} frames in, {} out, data device {}; its network: {} DHCP leases, {} DNS answers, {} TCP refused",
                self.commands, self.frames_in, self.frames_out, if self.netdev_up { "up" } else { "down" }, self.net.dhcp_acks, self.net.dns_answers, self.net.tcp_rejects)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn send(m: &mut Nt26, t: &mut u64, kind: u8, payload: &[u8]) {
        let mut f = vec![payload.len() as u8, (payload.len() >> 8) as u8 & 0x0f, kind << 2, 0];
        f[3] = checksum(&f);
        f.extend_from_slice(payload);
        for b in f { *t += 1; m.receive(b, Some(BAUD), *t); }
    }
    /// Frames the module sent within `ms`, as (type, payload).
    fn frames(m: &mut Nt26, t: &mut u64, ms: u64) -> Vec<(u8, Vec<u8>)> {
        let mut bytes = Vec::new();
        for _ in 0..ms { *t += 1000; if let Some((_, d)) = m.transmit(*t) { bytes.extend(d); } }
        let mut out = Vec::new();
        while bytes.len() >= 4 {
            assert_eq!(checksum(&bytes), bytes[3]);
            let len = bytes[0] as usize | ((bytes[1] as usize & 0x0f) << 8);
            out.push(((bytes[2] >> 2) & 3, bytes[4..4 + len].to_vec()));
            bytes.drain(..4 + len);
        }
        out
    }

    #[test]
    fn answers_at_frames_while_the_soc_is_awake() {
        let mut m = Nt26::new();
        let mut t = 0;
        assert_eq!(m.lines_out(0), vec![("srdy", true, 0)], "idle: SRDY high");
        m.line_in("mrdy", false, t);
        assert_eq!(m.lines_out(0), vec![("srdy", false, 0)], "the SoC wakes it: SRDY low");
        send(&mut m, &mut t, TYPE_AT, b"AT+CGSN=1\r");
        let f = frames(&mut m, &mut t, 3);
        assert_eq!(f, vec![(TYPE_AT, format!("\r\n+CGSN: \"{IMEI}\"\r\n\r\nOK\r\n").into_bytes())]);
        let pulses = m.lines_out(t);
        assert_eq!(&pulses[..2], &[("srdy", true, 1 + 13), ("srdy", false, 14 + ACK_PULSE_US)], "the acknowledgement");
    }

    #[test]
    fn waits_for_mrdy_and_wakes_the_soc() {
        let mut m = Nt26::new();
        let mut t = 0;
        m.line_in("mrdy", false, t);
        send(&mut m, &mut t, TYPE_AT, b"AT\r");
        m.line_in("mrdy", true, t);
        assert!(frames(&mut m, &mut t, 3).is_empty(), "nothing goes while the SoC sleeps");
        assert!(m.lines_out(t).iter().any(|&(_, level, _)| !level), "SRDY low asks it to wake");
        m.line_in("mrdy", false, t);
        assert_eq!(frames(&mut m, &mut t, 3), vec![(TYPE_AT, b"\r\nOK\r\n".to_vec())]);
    }

    #[test]
    fn handshake_then_dhcp_through_the_operator_network() {
        let mut m = Nt26::new();
        let mut t = 0;
        m.line_in("mrdy", false, t);
        send(&mut m, &mut t, TYPE_ETHERNET, &HANDSHAKE_REQUEST);
        assert_eq!(frames(&mut m, &mut t, 3), vec![(TYPE_ETHERNET, HANDSHAKE_ACK.to_vec())]);
        assert!(m.netdev_up);
        // a DHCP DISCOVER from the SoC's netif
        let mac = [0x24, 0x0a, 0xc4, 1, 2, 3];
        let mut bootp = vec![0u8; 240];
        bootp[0] = 1; bootp[1] = 1; bootp[2] = 6; bootp[28..34].copy_from_slice(&mac); bootp[236..240].copy_from_slice(&[0x63, 0x82, 0x53, 0x63]);
        bootp.extend_from_slice(&[53, 1, 1, 255]);
        let mut udp = vec![0, 68, 0, 67]; udp.extend(((8 + bootp.len()) as u16).to_be_bytes()); udp.extend([0, 0]); udp.extend(&bootp);
        let mut ip = vec![0x45, 0, 0, 0, 0, 0, 0, 0, 64, 17, 0, 0, 0, 0, 0, 0, 255, 255, 255, 255];
        let total = (20 + udp.len()) as u16; ip[2..4].copy_from_slice(&total.to_be_bytes());
        let sum = ip.chunks(2).map(|w| u32::from(w[0]) << 8 | u32::from(w[1])).sum::<u32>();
        let check = !((sum & 0xffff) + (sum >> 16)) as u16; ip[10..12].copy_from_slice(&check.to_be_bytes()); ip.extend(&udp);
        let mut eth = vec![0xff; 6]; eth.extend(mac); eth.extend([8, 0]); eth.extend(ip);
        send(&mut m, &mut t, TYPE_ETHERNET, &eth);
        let f = frames(&mut m, &mut t, 3);
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].1[0..6], mac, "an OFFER back to the netif");
    }
}
