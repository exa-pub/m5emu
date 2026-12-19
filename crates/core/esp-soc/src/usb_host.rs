//! The computer at the other end of a board's USB cable: a USB host with one root port. Once a
//! device attaches it does what an operating system does (USB 2.0 §9.1.2, §7.1.7): waits for the
//! connection to settle, resets the port, reads the device descriptor, assigns an address, reads
//! the configuration and the strings, selects the configuration and binds a class driver to each
//! function it knows. Then it keeps the bus busy with a frame every millisecond and polls the
//! functions' endpoints.
//!
//! Class drivers: CDC-ACM (a serial port, `ttyACM0` — the bytes the console shows as `usb` and
//! the console's input) and the USB video class (`uvc`: a viewer opens the camera, and the frames
//! it streams are checked and counted on the console). The driver list is the place for HID and
//! mass storage; an interface no driver claims is listed and left alone.
//!
//! The host runs at frame granularity: it issues a transaction, and when the device NAKs it tries
//! again next frame (a real host retries within the frame, but the firmware cannot answer before
//! it runs again anyway). A full-speed frame carries at most 19 bulk packets of 64 bytes
//! (USB 2.0 §5.8.4); that is the budget per frame. Periodic (isochronous) transactions go first
//! and take their share of it.
use esp_periph::usb::{Handshake, UsbPort};
use std::collections::VecDeque;

pub mod uvc;

/// Attach debounce (USB 2.0 §7.1.7.3 TATTDB), reset (§7.1.7.5 TDRST at a root port, 10 ms
/// minimum; operating systems use 10 to 50) and reset recovery (§7.1.7.5 TRSTRCY), in frames.
const DEBOUNCE_MS: u32 = 100;
const RESET_MS: u32 = 20;
const RECOVERY_MS: u32 = 10;
/// SET_ADDRESS recovery (§9.2.6.3 TDSETADDR).
const SET_ADDRESS_MS: u32 = 2;
/// A control transfer that makes no progress for this long has failed (§9.2.6.4: 5 s for a
/// request with a data stage).
const CONTROL_TIMEOUT_MS: u32 = 5000;
/// Packets per frame.
const FRAME_PACKETS: u32 = 19;
/// The address the host gives the device.
const ADDRESS: u8 = 1;
/// What the serial driver keeps of input the device has not taken yet.
const TX_LIMIT: usize = 1 << 20;

/// A standard device request (USB 2.0 §9.3).
fn request(request_type: u8, request: u8, value: u16, index: u16, length: u16) -> [u8; 8] {
    let [v0, v1] = value.to_le_bytes(); let [i0, i1] = index.to_le_bytes(); let [l0, l1] = length.to_le_bytes();
    [request_type, request, v0, v1, i0, i1, l0, l1]
}
/// The 16-bit units after a string descriptor's header (USB 2.0 §9.6.7).
fn utf16_units(descriptor: &[u8]) -> impl Iterator<Item = u16> + '_ {
    descriptor.get(2..).unwrap_or_default().as_chunks::<2>().0.iter().map(|&c| u16::from_le_bytes(c))
}
fn get_descriptor(kind: u8, index: u8, lang: u16, length: u16) -> [u8; 8] { request(0x80, 6, (u16::from(kind) << 8) | u16::from(index), lang, length) }

/// An endpoint descriptor (USB 2.0 §9.6.6): bEndpointAddress, the transfer type of bmAttributes,
/// wMaxPacketSize and bInterval.
#[derive(Clone, Debug)]
pub struct Endpoint { pub address: u8, pub kind: u8, pub size: usize, pub interval: u8 }
/// One alternate setting of an interface (USB 2.0 §9.6.5), its endpoints, and the class-specific
/// descriptors between its interface descriptor and the next.
#[derive(Clone, Debug)]
pub struct Alt { pub number: u8, pub alt: u8, pub class: u8, pub subclass: u8, pub protocol: u8, pub endpoints: Vec<Endpoint>, pub extra: Vec<u8> }

/// What the host knows about the attached device.
#[derive(Clone, Debug, Default, emu_snap::Snap)]
pub struct DeviceInfo {
    pub vid: u16, pub pid: u16, pub class: u8,
    pub manufacturer: String, pub product: String, pub serial: String,
    /// (interface number, class, subclass, protocol) of every interface, alternate setting 0
    pub interfaces: Vec<(u8, u8, u8, u8)>,
    pub configured: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
enum Stage { Setup, DataIn, DataOut, StatusIn, StatusOut }

/// One control transfer in flight on the default pipe.
#[derive(emu_snap::Snap)]
struct Control { setup: [u8; 8], out: Vec<u8>, data: Vec<u8>, stage: Stage, frames: u32 }
impl Control {
    fn new(setup: [u8; 8], out: Vec<u8>) -> Control { Control { setup, out, data: Vec::new(), stage: Stage::Setup, frames: 0 } }
    fn length(&self) -> usize { u16::from_le_bytes([self.setup[6], self.setup[7]]) as usize }
    fn device_to_host(&self) -> bool { self.setup[0] & 0x80 != 0 }
}

/// What the host does next while it enumerates.
#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
enum Step { DeviceHead, SetAddress, Device, ConfigHead, Config, Languages, Strings, SetConfig, Functions, Done }

#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
enum State { Detached, Debounce, Reset, Recovery, Wait, Enumerating, Running, Failed }

/// The CDC-ACM serial driver bound to one communication interface and its data interface
/// (CDC 1.2 §3.4, PSTN 1.2 §6.3).
#[derive(Clone, Debug, emu_snap::Snap)]
struct CdcAcm { comm: u8, ep_in: u8, ep_out: u8, mps_in: usize, mps_out: usize,
                 /// 0: line coding to set, 1: control line state to set, 2: open
                 stage: u8 }

#[derive(emu_snap::Snap)]
pub struct UsbHost {
    state: State,
    timer: u32,
    frame: u16,
    addr: u8,
    ep0_mps: usize,
    step: Step,
    control: Option<Control>,
    config: Vec<u8>,
    langs: Vec<u16>,
    strings: VecDeque<(u8, u8)>,
    acm: Vec<CdcAcm>,
    uvc: Vec<uvc::Uvc>,
    pub device: Option<DeviceInfo>,
    /// bytes for the device's serial port, waiting for a configured CDC-ACM function
    tx: VecDeque<u8>,
    /// bytes from it, until the console takes them
    rx: Vec<u8>,
    pub bytes_in: u64, pub bytes_out: u64,
    pub enumerations: u32,
    pub log: bool,
}

impl Default for UsbHost { fn default() -> Self { Self::new() } }

impl UsbHost {
    pub fn new() -> UsbHost {
        UsbHost { state: State::Detached, timer: 0, frame: 0, addr: 0, ep0_mps: 64, step: Step::DeviceHead, control: None,
                  config: Vec::new(), langs: Vec::new(), strings: VecDeque::new(), acm: Vec::new(), uvc: Vec::new(), device: None,
                  tx: VecDeque::new(), rx: Vec::new(), bytes_in: 0, bytes_out: 0, enumerations: 0, log: false }
    }

    /// A serial port is open on the device (a configured CDC-ACM function).
    pub fn serial_open(&self) -> bool { self.state == State::Running && self.acm.iter().any(|a| a.stage == 2) }
    /// Whether anything is attached and the host is talking to it.
    pub fn busy(&self) -> bool { self.state != State::Detached }
    /// Bytes typed into the device's serial port. They wait until the port exists, as for a
    /// terminal that opens it as soon as it appears.
    pub fn serial_write(&mut self, data: &[u8]) {
        self.tx.extend(data);
        if self.tx.len() > TX_LIMIT { let cut = self.tx.len() - TX_LIMIT; self.tx.drain(..cut); }
    }
    /// Bytes the device sent through its serial port since the last call.
    pub fn serial_take(&mut self) -> Vec<u8> { std::mem::take(&mut self.rx) }

    fn say(&self, what: impl AsRef<str>) { if self.log { eprintln!("[usb-host] {}", what.as_ref()); } }

    fn detach(&mut self) {
        if self.state != State::Detached { self.say("device detached"); }
        self.state = State::Detached; self.control = None; self.acm.clear(); self.uvc.clear(); self.device = None; self.addr = 0;
    }

    /// One millisecond of bus time.
    pub fn frame(&mut self, port: &mut dyn UsbPort) {
        if !port.attached() { self.detach(); return; }
        match self.state {
            State::Detached => { self.say("device attached"); self.state = State::Debounce; self.timer = DEBOUNCE_MS; port.idle(); }
            State::Debounce => { port.idle(); if self.tick() { port.reset_begin(); self.state = State::Reset; self.timer = RESET_MS; } }
            State::Reset => if self.tick() {
                port.reset_end();
                self.addr = 0; self.ep0_mps = 64; self.config.clear(); self.langs.clear(); self.strings.clear(); self.acm.clear(); self.uvc.clear();
                self.device = Some(DeviceInfo::default());
                self.state = State::Recovery; self.timer = RECOVERY_MS;
            },
            State::Failed => self.sof(port),
            _ => {
                self.sof(port);
                let state = self.state;
                if matches!(state, State::Recovery | State::Wait) && self.tick() {
                    self.state = State::Enumerating;
                    if state == State::Recovery { self.step = Step::DeviceHead; self.enumerations += 1; }
                }
                let mut budget = FRAME_PACKETS;
                if self.state == State::Enumerating { self.enumerate(port, &mut budget); }
                if self.state == State::Running { self.run_functions(port, &mut budget); }
            }
        }
    }
    fn tick(&mut self) -> bool { self.timer = self.timer.saturating_sub(1); self.timer == 0 }
    fn sof(&mut self, port: &mut dyn UsbPort) { self.frame = (self.frame + 1) & 0x7ff; port.sof(self.frame); }

    /// Run the control transfer in flight as far as the device lets it this frame. Returns its
    /// result once it has finished: the data stage's bytes, or the handshake that ended it.
    fn control(&mut self, port: &mut dyn UsbPort, budget: &mut u32) -> Option<Result<Vec<u8>, Handshake>> {
        let addr = self.addr; let mps = self.ep0_mps;
        let c = self.control.as_mut()?;
        c.frames += 1;
        if c.frames > CONTROL_TIMEOUT_MS { return Some(Err(Handshake::Timeout)); }
        while *budget > 0 {
            *budget -= 1;
            match c.stage {
                Stage::Setup => match port.setup(addr, c.setup) {
                    Handshake::Ack => c.stage = if c.length() == 0 { Stage::StatusIn } else if c.device_to_host() { Stage::DataIn } else { Stage::DataOut },
                    Handshake::Nak => return None,
                    h => return Some(Err(h)),
                },
                Stage::DataIn => match port.input(addr, 0) {
                    Ok(p) => {
                        let short = p.len() < mps;
                        c.data.extend_from_slice(&p);
                        if short || c.data.len() >= c.length() { c.data.truncate(c.length()); c.stage = Stage::StatusOut; }
                    }
                    Err(Handshake::Nak) => return None,
                    Err(h) => return Some(Err(h)),
                },
                Stage::DataOut => {
                    // the data stage ends when wLength bytes have gone (USB 2.0 §8.5.3.2)
                    let n = c.out.len().min(mps);
                    match port.out(addr, 0, &c.out[..n]) {
                        Handshake::Ack => { c.data.extend(c.out.drain(..n)); if c.out.is_empty() { c.stage = Stage::StatusIn; } }
                        Handshake::Nak => return None,
                        h => return Some(Err(h)),
                    }
                }
                Stage::StatusIn => match port.input(addr, 0) {
                    Ok(_) => return Some(Ok(std::mem::take(&mut c.data))),
                    Err(Handshake::Nak) => return None,
                    Err(h) => return Some(Err(h)),
                },
                Stage::StatusOut => match port.out(addr, 0, &[]) {
                    Handshake::Ack => return Some(Ok(std::mem::take(&mut c.data))),
                    Handshake::Nak => return None,
                    h => return Some(Err(h)),
                },
            }
        }
        None
    }

    fn issue(&mut self, setup: [u8; 8], out: Vec<u8>) { self.control = Some(Control::new(setup, out)); }

    fn enumerate(&mut self, port: &mut dyn UsbPort, budget: &mut u32) {
        if self.control.is_none() {
            match self.step {
                // the first read asks for 64 bytes and settles for the first packet: all it wants
                // is bMaxPacketSize0 (what Windows and Linux do; USB 2.0 §9.6.1). Until it is
                // known, a full-speed control pipe takes packets of up to 64 bytes.
                Step::DeviceHead => self.issue(get_descriptor(1, 0, 0, 64), Vec::new()),
                Step::SetAddress => self.issue(request(0, 5, u16::from(ADDRESS), 0, 0), Vec::new()),
                Step::Device => self.issue(get_descriptor(1, 0, 0, 18), Vec::new()),
                Step::ConfigHead => self.issue(get_descriptor(2, 0, 0, 9), Vec::new()),
                Step::Config => { let total = u16::from_le_bytes([self.config[2], self.config[3]]); self.issue(get_descriptor(2, 0, 0, total), Vec::new()) }
                Step::Languages => self.issue(get_descriptor(3, 0, 0, 255), Vec::new()),
                Step::Strings => match self.strings.front() {
                    Some(&(_, index)) => self.issue(get_descriptor(3, index, self.langs[0], 255), Vec::new()),
                    None => { self.step = Step::SetConfig; return self.enumerate(port, budget); }
                },
                Step::SetConfig => self.issue(request(0, 9, u16::from(self.config[5]), 0, 0), Vec::new()),
                Step::Functions => match self.function_request() {
                    Some((setup, out)) => self.issue(setup, out),
                    None => { self.step = Step::Done; return self.enumerate(port, budget); }
                },
                Step::Done => { self.state = State::Running; self.say(format!("configured: {}", self.describe())); return; }
            }
        }
        let Some(result) = self.control(port, budget) else { return };
        let (setup, stage, frames) = self.control.take().map(|c| (c.setup, c.stage, c.frames)).unwrap_or((Default::default(), Stage::Setup, 0));
        if let Err(h) = result { self.say(format!("request {setup:02x?}: {h:?} in the {stage:?} stage after {frames} ms")); }
        if self.step == Step::Functions { self.function_answer(result); return; }
        match result {
            Ok(data) => self.advance(data),
            Err(h) => {
                // a STALLed string or class request is not fatal; a failed descriptor read is
                match self.step {
                    Step::Languages => { self.say(format!("no string descriptors ({h:?})")); self.strings.clear(); self.step = Step::SetConfig; }
                    Step::Strings => { self.strings.pop_front(); }
                    step => { self.say(format!("enumeration failed at {step:?}: {h:?}")); self.state = State::Failed; }
                }
            }
        }
    }

    fn advance(&mut self, data: Vec<u8>) {
        match self.step {
            Step::DeviceHead => {
                if data.len() < 8 { self.say("short device descriptor"); self.state = State::Failed; return; }
                self.ep0_mps = usize::from(data[7]).max(8);
                self.step = Step::SetAddress;
            }
            Step::SetAddress => { self.addr = ADDRESS; self.step = Step::Device; self.state = State::Wait; self.timer = SET_ADDRESS_MS; }
            Step::Device => {
                if data.len() < 18 { self.say("short device descriptor"); self.state = State::Failed; return; }
                let d = self.device.get_or_insert_with(Default::default);
                d.vid = u16::from_le_bytes([data[8], data[9]]); d.pid = u16::from_le_bytes([data[10], data[11]]); d.class = data[4];
                for (kind, index) in [(0u8, data[14]), (1, data[15]), (2, data[16])] { if index != 0 { self.strings.push_back((kind, index)); } }
                self.step = Step::ConfigHead;
            }
            Step::ConfigHead => {
                if data.len() < 9 { self.say("short configuration descriptor"); self.state = State::Failed; return; }
                self.config = data; self.step = Step::Config;
            }
            Step::Config => { self.config = data; self.parse_config(); self.step = if self.strings.is_empty() { Step::SetConfig } else { Step::Languages }; }
            Step::Languages => {
                self.langs = utf16_units(&data).collect();
                self.step = if self.langs.is_empty() { self.strings.clear(); Step::SetConfig } else { Step::Strings };
            }
            Step::Strings => {
                let text: String = char::decode_utf16(utf16_units(&data)).map(|c| c.unwrap_or('\u{fffd}')).collect();
                if let (Some((kind, _)), Some(d)) = (self.strings.pop_front(), self.device.as_mut()) {
                    match kind { 0 => d.manufacturer = text, 1 => d.product = text, _ => d.serial = text }
                }
            }
            Step::SetConfig => {
                if let Some(d) = self.device.as_mut() { d.configured = true; }
                self.step = Step::Functions;
            }
            Step::Functions | Step::Done => {}
        }
    }

    /// The next request of a bound function's driver as it sets the function up: the serial
    /// ports first, then the cameras.
    fn function_request(&self) -> Option<([u8; 8], Vec<u8>)> {
        if let Some(a) = self.acm.iter().find(|a| a.stage < 2) {
            // what a terminal does when it opens the port: 115200 8N1 (SET_LINE_CODING), then
            // DTR and RTS raised (SET_CONTROL_LINE_STATE), PSTN 1.2 §6.3.10, §6.3.12
            let comm = u16::from(a.comm);
            return Some(if a.stage == 0 {
                let mut coding = 115_200u32.to_le_bytes().to_vec(); coding.extend([0, 0, 8]);
                (request(0x21, 0x20, 0, comm, 7), coding)
            } else {
                (request(0x21, 0x22, 3, comm, 0), Vec::new())
            });
        }
        self.uvc.iter().find(|u| u.busy()).and_then(uvc::Uvc::request)
    }
    /// The result of the request `function_request` named goes to the driver that made it.
    fn function_answer(&mut self, result: Result<Vec<u8>, Handshake>) {
        if let Some(a) = self.acm.iter_mut().find(|a| a.stage < 2) {
            if let Err(h) = result { if self.log { eprintln!("[usb-host] CDC request failed: {h:?}"); } }
            a.stage += 1;
        } else if let Some(u) = self.uvc.iter_mut().find(|u| u.busy()) {
            if let Some(line) = u.answer(result) { eprintln!("[usb] {line}"); }
        }
    }

    /// Walk the configuration descriptor (USB 2.0 §9.6.3-9.6.6) and bind drivers: a CDC-ACM
    /// communication interface (class 2, subclass 2) takes the next data interface (class 10)
    /// with a bulk IN and a bulk OUT endpoint; the video class driver takes the streaming
    /// interfaces of each video control interface.
    fn parse_config(&mut self) {
        let mut alts: Vec<Alt> = Vec::new();
        let mut i = 0;
        while i + 2 <= self.config.len() {
            let len = usize::from(self.config[i]);
            if len < 2 || i + len > self.config.len() { break; }
            let d = &self.config[i..i + len];
            match d[1] {
                4 if len >= 9 => alts.push(Alt { number: d[2], alt: d[3], class: d[5], subclass: d[6], protocol: d[7], endpoints: Vec::new(), extra: Vec::new() }),
                5 if len >= 7 => if let Some(a) = alts.last_mut() {
                    a.endpoints.push(Endpoint { address: d[2], kind: d[3] & 3, size: usize::from(u16::from_le_bytes([d[4], d[5]])), interval: d[6] });
                },
                // an interface association (USB 2.0 ECN, IAD) groups interfaces; it belongs to none
                0x0b => {}
                _ => if let Some(a) = alts.last_mut() { a.extra.extend_from_slice(d); },
            }
            i += len;
        }
        let interfaces: Vec<&Alt> = alts.iter().filter(|a| a.alt == 0).collect();
        for (k, f) in interfaces.iter().enumerate() {
            if (f.class, f.subclass) != (2, 2) { continue; }
            let Some(data) = interfaces[k + 1..].iter().find(|f| f.class == 10) else { continue };
            let bulk_in = data.endpoints.iter().find(|e| e.address & 0x80 != 0 && e.kind == 2);
            let bulk_out = data.endpoints.iter().find(|e| e.address & 0x80 == 0 && e.kind == 2);
            if let (Some(i), Some(o)) = (bulk_in, bulk_out) {
                self.acm.push(CdcAcm { comm: f.number, ep_in: i.address & 0xf, ep_out: o.address & 0xf, mps_in: (i.size & 0x7ff).max(8), mps_out: (o.size & 0x7ff).max(8), stage: 0 });
            }
        }
        let log = self.log;
        self.uvc = uvc::Uvc::bind(&alts, &mut |line| if log { eprintln!("[usb-host] {line}"); });
        if let Some(d) = self.device.as_mut() { d.interfaces = interfaces.iter().map(|f| (f.number, f.class, f.subclass, f.protocol)).collect(); }
    }

    /// The bound functions' traffic for this frame: the serial port's bytes out, then its bulk IN
    /// endpoint polled until it NAKs.
    fn run_functions(&mut self, port: &mut dyn UsbPort, budget: &mut u32) {
        let (addr, frame) = (self.addr, self.frame);
        for u in self.uvc.iter_mut().filter(|u| u.due(frame)) {
            if u.isochronous() {
                // one transaction per service interval, whatever it brings
                let cost = (u.packet_size().div_ceil(64) as u32).max(1);
                if *budget < cost { break; }
                *budget -= cost;
                if let Ok(p) = port.input(addr, u.endpoint()) { u.packet(&p); }
            } else {
                while *budget > 0 {
                    *budget -= 1;
                    match port.input(addr, u.endpoint()) {
                        Ok(p) => if u.packet(&p) { break },
                        Err(_) => break,
                    }
                }
            }
        }
        let Some(a) = self.acm.first().cloned() else { return };
        while *budget > 0 && !self.tx.is_empty() {
            *budget -= 1;
            let n = self.tx.len().min(a.mps_out);
            let chunk: Vec<u8> = self.tx.iter().take(n).copied().collect();
            match port.out(self.addr, a.ep_out, &chunk) {
                Handshake::Ack => { self.tx.drain(..n); self.bytes_out += n as u64; }
                _ => break,
            }
        }
        while *budget > 0 {
            *budget -= 1;
            match port.input(self.addr, a.ep_in) {
                Ok(p) => { self.bytes_in += p.len() as u64; self.rx.extend_from_slice(&p); }
                Err(_) => break,
            }
        }
    }

    fn describe(&self) -> String {
        let Some(d) = &self.device else { return "nothing attached".into() };
        let name = [d.manufacturer.as_str(), d.product.as_str()].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(" ");
        let functions: Vec<String> = d.interfaces.iter().map(|&(n, c, s, p)| match (c, s) {
            (2, 2) => format!("{n}: CDC-ACM"), (10, _) => format!("{n}: CDC data"), (3, _) => format!("{n}: HID"),
            (8, _) => format!("{n}: mass storage"), (1, _) => format!("{n}: audio"), (0xff, _) => format!("{n}: vendor"),
            (0x0e, 1) => format!("{n}: video control"), (0x0e, 2) => format!("{n}: video streaming"),
            _ => format!("{n}: class {c:#04x}/{s:#04x}/{p:#04x}"),
        }).collect();
        format!("{:04x}:{:04x} \"{}\" [{}]", d.vid, d.pid, name, functions.join(", "))
    }

    /// One line for the end-of-run report, empty when no device ever attached.
    pub fn report(&self) -> String {
        if self.enumerations == 0 && self.state == State::Detached { return String::new(); }
        let state = match self.state {
            State::Running => format!("configured {}", self.describe()),
            State::Failed => "enumeration failed".into(),
            State::Detached => "detached".into(),
            _ => "enumerating".into(),
        };
        let video: String = self.uvc.iter().map(|u| format!(", {}", u.summary())).collect();
        format!("[emu] usb host: {state}; {} enumerations, serial {} bytes in, {} out{video}", self.enumerations, self.bytes_in, self.bytes_out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A device that answers like firmware would, transaction by transaction: a CDC-ACM
    /// function that echoes what it gets.
    struct Fake { addr: u8, attached: bool, setups: Vec<[u8; 8]>, pending_in: VecDeque<Vec<u8>>, echo: VecDeque<u8>, pending_addr: Option<u8>, line_state: u16 }
    const DEVICE: [u8; 18] = [18, 1, 0, 2, 0xef, 2, 1, 64, 0x3a, 0x30, 0x01, 0x40, 0, 1, 1, 2, 0, 1];
    fn config() -> Vec<u8> {
        let mut c = vec![9, 2, 0, 0, 2, 1, 0, 0x80, 50];
        c.extend([9, 4, 0, 0, 1, 2, 2, 0, 0]);
        c.extend([7, 5, 0x81, 3, 8, 0, 16]);
        c.extend([9, 4, 1, 0, 2, 10, 0, 0, 0]);
        c.extend([7, 5, 0x02, 2, 64, 0, 0]);
        c.extend([7, 5, 0x82, 2, 64, 0, 0]);
        let n = c.len() as u16; c[2..4].copy_from_slice(&n.to_le_bytes()); c
    }
    fn string(s: &str) -> Vec<u8> { let mut v = vec![0, 3]; for u in s.encode_utf16() { v.extend(u.to_le_bytes()); } v[0] = v.len() as u8; v }
    impl UsbPort for Fake {
        fn attached(&self) -> bool { self.attached }
        fn reset_begin(&mut self) { self.addr = 0; }
        fn reset_end(&mut self) {}
        fn sof(&mut self, _: u16) {}
        fn idle(&mut self) {}
        fn setup(&mut self, addr: u8, p: [u8; 8]) -> Handshake {
            if addr != self.addr { return Handshake::Timeout; }
            self.setups.push(p);
            let len = usize::from(u16::from_le_bytes([p[6], p[7]]));
            let reply = match (p[0], p[1], p[3]) {
                (0x80, 6, 1) => DEVICE.to_vec(), (0x80, 6, 2) => config(),
                (0x80, 6, 3) => if p[2] == 0 { vec![4, 3, 9, 4] } else { string(["", "Espressif", "CDC"][usize::from(p[2])]) },
                (0, 5, _) => { self.pending_addr = Some(p[2]); vec![] }
                (0x21, 0x22, _) => { self.line_state = u16::from(p[2]); vec![] }
                _ => vec![],
            };
            self.pending_in = reply[..len.min(reply.len())].chunks(64).map(<[u8]>::to_vec).collect();
            Handshake::Ack
        }
        fn out(&mut self, addr: u8, ep: u8, data: &[u8]) -> Handshake {
            if addr != self.addr { return Handshake::Timeout; }
            if ep == 2 { self.echo.extend(data); }
            Handshake::Ack
        }
        fn input(&mut self, addr: u8, ep: u8) -> Result<Vec<u8>, Handshake> {
            if addr != self.addr { return Err(Handshake::Timeout); }
            match ep {
                0 => { let p = self.pending_in.pop_front().unwrap_or_default(); if self.pending_in.is_empty() { if let Some(a) = self.pending_addr.take() { self.addr = a; } } Ok(p) }
                2 if !self.echo.is_empty() => Ok(self.echo.drain(..).collect()),
                _ => Err(Handshake::Nak),
            }
        }
    }

    #[test]
    fn enumerates_a_cdc_acm_device_and_talks_to_it() {
        let mut dev = Fake { addr: 0, attached: true, setups: Vec::new(), pending_in: VecDeque::new(), echo: VecDeque::new(), pending_addr: None, line_state: 0 };
        let mut host = UsbHost::new();
        host.serial_write(b"print(1+1)\r\n");
        for _ in 0..300 { host.frame(&mut dev); }
        assert!(host.serial_open(), "{}", host.report());
        let d = host.device.clone().unwrap();
        assert_eq!((d.vid, d.pid, d.manufacturer.as_str(), d.product.as_str()), (0x303a, 0x4001, "Espressif", "CDC"));
        assert_eq!(dev.addr, ADDRESS);
        assert_eq!(dev.line_state, 3, "DTR and RTS raised");
        assert_eq!(host.serial_take(), b"print(1+1)\r\n");
        assert!(host.report().contains("CDC-ACM"), "{}", host.report());
        dev.attached = false;
        host.frame(&mut dev);
        assert!(!host.busy());
    }
    /// A camera as TinyUSB's video class builds it (one MJPEG frame, an isochronous endpoint in
    /// alternate setting 1), answering the probe and commit controls and streaming a small JPEG
    /// image in payloads of 8 bytes, the frame ID toggling.
    struct Cam { addr: u8, pending_addr: Option<u8>, pending_in: VecDeque<Vec<u8>>, alt: u8, committed: bool, probe: Vec<u8>, payloads: VecDeque<Vec<u8>>, fid: u8, requests: Vec<(u8, u8)> }
    const JPEG: [u8; 27] = [0xff, 0xd8, 0xff, 0xc0, 0, 11, 8, 0, 120, 0, 160, 1, 1, 0x11, 0, 0xff, 0xda, 0, 2, 1, 2, 3, 4, 5, 6, 0xff, 0xd9];
    fn cam_config() -> Vec<u8> {
        let mut c = vec![9, 2, 0, 0, 2, 1, 0, 0x80, 50];
        c.extend([8, 0x0b, 0, 2, 0x0e, 3, 0, 0]);                                // IAD
        c.extend([9, 4, 0, 0, 0, 0x0e, 1, 0, 0]);                                 // video control
        c.extend([13, 0x24, 1, 0x50, 0x01, 13, 0, 0x80, 0x8d, 0x5b, 0, 1, 1]);    // header, UVC 1.5, streaming interface 1
        c.extend([9, 4, 1, 0, 0, 0x0e, 2, 0, 0]);                                 // video streaming, alternate setting 0
        c.extend([14, 0x24, 1, 1, 0, 0, 0x81, 0, 0, 0, 0, 0, 1, 0]);              // input header
        c.extend([11, 0x24, 6, 1, 1, 0, 1, 0, 0, 0, 0]);                          // MJPEG format, default frame 1
        let mut frame = vec![30, 0x24, 7, 1, 0, 160, 0, 120, 0];                  // frame 1: 160x120
        frame.extend([0; 12]); frame.extend(333_333u32.to_le_bytes()); frame.extend([1]); frame.extend(333_333u32.to_le_bytes());
        c.extend(frame);
        c.extend([9, 4, 1, 1, 1, 0x0e, 2, 0, 0]);                                 // alternate setting 1
        c.extend([7, 5, 0x81, 0x05, 16, 0, 1]);                                   // isochronous IN, 16 bytes, every frame
        let n = c.len() as u16; c[2..4].copy_from_slice(&n.to_le_bytes()); c
    }
    impl UsbPort for Cam {
        fn attached(&self) -> bool { true }
        fn reset_begin(&mut self) { self.addr = 0; }
        fn reset_end(&mut self) {}
        fn sof(&mut self, _: u16) {}
        fn idle(&mut self) {}
        fn setup(&mut self, addr: u8, p: [u8; 8]) -> Handshake {
            if addr != self.addr { return Handshake::Timeout; }
            let len = usize::from(u16::from_le_bytes([p[6], p[7]]));
            let reply = match (p[0], p[1]) {
                (0x80, 6) if p[3] == 1 => [18, 1, 0, 2, 0xef, 2, 1, 64, 0x3a, 0x30, 0x00, 0x80, 0, 1, 0, 0, 0, 1].to_vec(),
                (0x80, 6) if p[3] == 2 => cam_config(),
                (0, 5) => { self.pending_addr = Some(p[2]); vec![] }
                (0x01, 11) => { self.alt = p[2]; self.requests.push((p[1], p[2])); vec![] }
                (0xa1, r) => {
                    self.requests.push((r, p[3]));
                    let mut probe = self.probe.clone();
                    probe[22..26].copy_from_slice(&16u32.to_le_bytes());   // dwMaxPayloadTransferSize
                    probe
                }
                (0x21, 1) => { self.requests.push((1, p[3])); if p[3] == 2 { self.committed = true; } vec![] }
                _ => vec![],
            };
            self.pending_in = reply[..len.min(reply.len())].chunks(64).map(<[u8]>::to_vec).collect();
            Handshake::Ack
        }
        fn out(&mut self, addr: u8, _: u8, data: &[u8]) -> Handshake {
            if addr != self.addr { return Handshake::Timeout; }
            if data.len() == 48 { self.probe = data.to_vec(); }
            Handshake::Ack
        }
        fn input(&mut self, addr: u8, ep: u8) -> Result<Vec<u8>, Handshake> {
            if addr != self.addr { return Err(Handshake::Timeout); }
            match ep {
                0 => { let p = self.pending_in.pop_front().unwrap_or_default(); if self.pending_in.is_empty() { if let Some(a) = self.pending_addr.take() { self.addr = a; } } Ok(p) }
                1 if self.alt == 1 && self.committed => {
                    if self.payloads.is_empty() {
                        self.fid ^= 1;
                        let chunks: Vec<&[u8]> = JPEG.chunks(6).collect();
                        for (k, c) in chunks.iter().enumerate() {
                            let mut p = vec![2, self.fid | if k + 1 == chunks.len() { 2 } else { 0 }];
                            p.extend_from_slice(c);
                            self.payloads.push_back(p);
                        }
                    }
                    Ok(self.payloads.pop_front().unwrap())
                }
                _ => Ok(Vec::new()),
            }
        }
    }

    #[test]
    fn opens_a_uvc_camera_and_counts_its_frames() {
        let mut cam = Cam { addr: 0, pending_addr: None, pending_in: VecDeque::new(), alt: 0, committed: false, probe: vec![0; 48], payloads: VecDeque::new(), fid: 0, requests: Vec::new() };
        let mut host = UsbHost::new();
        for _ in 0..400 { host.frame(&mut cam); }
        // SET_INTERFACE 0, GET_DEF, SET_CUR, GET_CUR, then the probe: SET_CUR, GET_MIN, GET_MAX,
        // SET_CUR, GET_CUR, the commit, SET_INTERFACE 1
        assert_eq!(cam.requests, [(11, 0), (0x87, 1), (1, 1), (0x81, 1), (1, 1), (0x82, 1), (0x83, 1), (1, 1), (0x81, 1), (1, 2), (11, 1)]);
        assert_eq!((cam.probe[2], cam.probe[3], u32::from_le_bytes(cam.probe[4..8].try_into().unwrap())), (1, 1, 333_333));
        let u = &host.uvc[0];
        assert!(u.streaming());
        assert!(u.frames > 10, "{}", host.report());
        assert_eq!(u.broken, 0);
        assert_eq!(uvc::jpeg_size(&JPEG), Some((160, 120)));
        assert!(host.report().contains("video 160x120"), "{}", host.report());
    }
}
