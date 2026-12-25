//! The board's USB serial ports as a computer drives them (`BoardModel::serial_ports`): bytes at
//! the baud rate of each side, DTR and RTS where the port takes them (the board's auto-reset
//! circuit, or the chip's own USB-Serial-JTAG), and the chip's enable input with what follows its
//! rise: the straps latched, a power-on reset.
//!
//! Without a program at a port nothing here runs but a look every half a millisecond of emulated
//! time, which shortens no scheduling round: a run is the same as one without ports. What the
//! program sends is timed by the host's clock, as input from the page is.
use super::*;
use crate::board::SerialLink;
use crate::hostport::{HostPort, PortEvent, DEFAULT_BAUD};

/// How long EN takes to rise to the level the chip starts at once nothing pulls it down: the RC of
/// 10 kΩ and 1 µF Espressif recommends at EN, to 0.75 of the supply (V_IH_nRST), 13.9 ms
/// (ESP32-S3 Hardware Design Guidelines, "Chip Power-up and Reset Timing",
/// https://docs.espressif.com/projects/esp-hardware-design-guidelines/en/latest/esp32s3/schematic-checklist.html;
/// ESP32-S3 datasheet, "DC Characteristics"). A guess for a board that has other parts there.
const EN_RISE_US: u64 = 13_900;
/// The scheduling quantum, in instructions, while a program looks for the ROM's download mode: from
/// the reset to the chip's first answer, for short rounds cost speed. An interrupt reaches a core
/// between rounds, and the ESP32's ROM leaves it some 80 instructions at
/// 40 MHz to take a byte of UART0 before it looks at UART1 and drops what came late
/// (`UartConnCheck`, `uart_buff_switch`): with the usual 64 nearly every byte is late.
const DOWNLOAD_QUANTUM: u32 = 2;
/// Looks at the ports per second of emulated time.
const POLLS: u64 = 2000;

/// A port, the machine's side.
struct Port {
    host: HostPort,
    link: SerialLink,
    open: bool,
    baud: u32,
    /// bytes from the host still to go over the line, with the baud the host's side had
    to_chip: std::collections::VecDeque<(u8, u32)>,
    /// when the byte on the line ends
    byte_ends: Option<u64>,
    /// the port's circuit pulls EN low
    en_low: bool,
    /// since the last reset: the chip heard a byte from here, and has sent one after that
    heard: bool,
    answered: bool,
}

#[derive(Default)]
pub(super) struct Ports {
    ports: Vec<Port>,
    /// the cycle of the next look, and of the next byte's end
    next: u64,
    next_byte: Option<u64>,
    /// the page holds the reset button down
    pub(super) button: bool,
    /// when EN reaches the level the chip starts at
    rises_at: Option<u64>,
    /// the usual quanta, plain and of the approximate timing, while `DOWNLOAD_QUANTUM` is in force
    usual_quantum: Option<(u64, Option<(u32, u32)>)>,
}

/// What a receiver at `to` baud makes of the frames (8 data bits, one stop bit) of `bytes`, each sent
/// at its own rate after an idle line, and whether a stop bit was missing.
fn heard(bytes: &[(u8, u32)], to: u32) -> (Vec<u8>, bool) {
    let (mut out, mut broken) = (Vec::with_capacity(bytes.len()), false);
    for &(byte, from) in bytes {
        // within what a UART tolerates over a frame
        if from.abs_diff(to) as u64 * 100 <= to as u64 * 3 { out.push(byte); continue; }
        if from == 0 || to == 0 { continue; }
        let line = (byte as u32) << 1 | 1 << 9;
        // the level half way into the receiver's bit `n` of a frame that starts at `t`, in 1/2 bits
        // of the receiver
        let level = |t2: u64| { let bit = t2 * from as u64 / (2 * to as u64); bit >= 10 || line >> bit & 1 != 0 };
        let end = 20 * to as u64 / from as u64;
        let mut t = 0;
        while t < end {
            if level(t) { t += 1; continue; }
            out.push((0..8).fold(0, |b, n| b | (level(t + 2 * n + 3) as u8) << n));
            let stop = level(t + 19);
            broken |= !stop;
            t += 19;
            while !stop && t < end && !level(t) { t += 1; }
        }
    }
    (out, broken)
}

impl<S: Soc> Machine<S> {
    /// Give every serial port of the board an end for the host: (the connector's id, its end), in
    /// the board's order.
    pub fn open_ports(&mut self) -> Vec<(String, HostPort)> {
        let specs = self.bus.board_ref().serial_ports();
        self.ports = Ports { ports: specs.iter().map(|s| Port { host: HostPort::default(), link: s.link, open: false, baud: DEFAULT_BAUD, to_chip: Default::default(), byte_ends: None, en_low: false, heard: false, answered: false }).collect(), ..Default::default() };
        specs.into_iter().zip(&self.ports.ports).map(|(s, p)| (s.id, p.host.clone())).collect()
    }

    /// Whether a program has a port open.
    pub fn port_in_use(&self) -> bool { self.ports.ports.iter().any(|p| p.open) }

    /// Whether the straps, or what overwrote them, started the ROM's download mode.
    pub fn in_download_mode(&mut self) -> bool {
        let straps = self.bus.straps();
        self.bus.pads().is_some_and(|g| straps.downloads(g.strap))
    }

    /// The chip comes out of a chip reset: it reads its strapping pins.
    pub(super) fn latch_straps(&mut self) {
        let straps = self.bus.straps();
        if let Some(g) = self.bus.pads() {
            let word = straps.sample(g);
            g.latch_straps(word);
        }
        self.start_rounds();
    }
    /// The strapping word after any other reset.
    pub(super) fn keep_straps(&mut self) {
        let forced = if self.bus.download_forced() { self.bus.straps().forced } else { None };
        if let Some(g) = self.bus.pads() { g.reset_straps(forced); }
        self.start_rounds();
    }

    /// After a reset: a download starts anew.
    fn start_rounds(&mut self) {
        if self.in_download_mode() { self.bus.stop_boot_watchdog(); }
        for p in &mut self.ports.ports { (p.heard, p.answered) = (false, false); }
        self.set_rounds();
    }

    /// Rounds as short as a download needs, or the usual ones again.
    fn set_rounds(&mut self) {
        if self.ports.ports.iter().any(|p| p.open && !p.answered && matches!(p.link, SerialLink::Uart(_))) && self.in_download_mode() {
            if self.ports.usual_quantum.is_some() { return; }
            self.ports.usual_quantum = Some((self.quantum, self.approximate_jit_timing));
            self.quantum = DOWNLOAD_QUANTUM as u64;
            if let Some((_, quantum)) = &mut self.approximate_jit_timing { *quantum = DOWNLOAD_QUANTUM; }
        } else if let Some((quantum, timing)) = self.ports.usual_quantum.take() { (self.quantum, self.approximate_jit_timing) = (quantum, timing); }
    }

    /// The reset button pressed or let go: it holds EN low.
    pub(super) fn reset_button(&mut self, down: bool) {
        self.ports.button = down;
        self.follow_enable();
    }

    /// EN after what pulls at it changed: low resets the chip at once, high starts it once the
    /// board's RC has charged.
    fn follow_enable(&mut self) {
        let low = self.ports.button || self.ports.ports.iter().any(|p| p.en_low);
        if low {
            self.ports.rises_at = None;
            if !self.host.held {
                self.host.held = true;
                self.host.requests.push(HostRequest::Enable(false));
                self.max_cycles = 0;
            }
        } else if self.host.held && self.ports.rises_at.is_none() {
            let at = self.bus.cycles() + EN_RISE_US * (S::CPU_HZ / 1_000_000);
            self.ports.rises_at = Some(at);
            self.ports.next = self.ports.next.min(at);
        }
    }

    /// Cycles until a byte from the host is complete: a scheduling round ends there.
    #[inline]
    pub(super) fn port_deadline(&self) -> Option<u64> { self.ports.next_byte.map(|at| at.saturating_sub(self.bus.cycles())) }
    #[inline]
    pub(super) fn port_due(&self) -> bool { self.bus.cycles() >= self.ports.next }

    /// What the programs at the ports did, and the bytes due now, both ways.
    #[cold]
    #[inline(never)]
    pub(super) fn port_step(&mut self) {
        for i in 0..self.ports.ports.len() {
            for e in self.ports.ports[i].host.take() { self.port_event(i, e); }
            self.port_send(i);
            self.port_receive(i);
        }
        let now = self.bus.cycles();
        self.ports.next_byte = self.ports.ports.iter().filter_map(|p| p.byte_ends).min();
        let mut next = now + S::CPU_HZ / POLLS;
        if let Some(at) = self.ports.rises_at {
            if now >= at {
                self.ports.rises_at = None;
                self.host.requests.push(HostRequest::Enable(true));
                self.max_cycles = 0;
            } else { next = next.min(at); }
        }
        if self.ports.ports.is_empty() && self.ports.rises_at.is_none() { next = u64::MAX; }
        self.ports.next = next.min(self.ports.next_byte.unwrap_or(u64::MAX));
    }

    fn port_event(&mut self, i: usize, e: PortEvent) {
        let p = &mut self.ports.ports[i];
        match e {
            PortEvent::Open => {
                p.open = true;
                p.baud = DEFAULT_BAUD;
                self.set_rounds();
                self.host.requests.push(HostRequest::PortOpened);
                self.max_cycles = 0;
            }
            PortEvent::Baud(baud) => p.baud = baud,
            PortEvent::Data(data) => match p.link {
                SerialLink::Usb => if !self.host.held && self.host.powered { self.bus.serial_input(&data); *self.bus.irq_dirty() = true; },
                SerialLink::Uart(_) => { let baud = p.baud; p.to_chip.extend(data.into_iter().map(|b| (b, baud))); }
            },
            PortEvent::Lines { dtr, rts } => self.port_lines(i, dtr, rts),
            PortEvent::Close => {
                p.open = false;
                if let SerialLink::Uart(n) = p.link { if let Some(u) = self.bus.uart(n) { u.leave_line(); } }
                self.port_lines(i, false, false);
                self.set_rounds();
            }
        }
    }

    fn port_lines(&mut self, i: usize, dtr: bool, rts: bool) {
        match self.ports.ports[i].link {
            SerialLink::Usb if self.host.held || !self.host.powered => {}
            SerialLink::Usb => { self.bus.usb_lines(dtr, rts); *self.bus.irq_dirty() = true; }
            SerialLink::Uart(_) => {
                let boot = self.bus.straps().boot_pin();
                self.ports.ports[i].en_low = self.bus.board().serial_lines(i, dtr, rts, boot);
                self.bus.touch_devices();
                self.follow_enable();
            }
        }
    }

    /// The host's bytes that are complete by now reach the chip.
    fn port_send(&mut self, i: usize) {
        let SerialLink::Uart(n) = self.ports.ports[i].link else { return };
        let now = self.bus.cycles();
        let dead = self.host.held || !self.host.powered;
        loop {
            let p = &mut self.ports.ports[i];
            let Some(&(byte, baud)) = p.to_chip.front() else { p.byte_ends = None; return };
            let time = 10 * S::CPU_HZ / baud.max(1) as u64;
            let ends = *p.byte_ends.get_or_insert(now + time);
            if now < ends { return; }
            p.to_chip.pop_front();
            // the next byte follows at once
            p.byte_ends = Some(ends + p.to_chip.front().map_or(0, |b| 10 * S::CPU_HZ / b.1.max(1) as u64));
            if dead { continue; }
            let Some(u) = self.bus.uart(n) else { continue };
            u.line_edges(byte, baud, S::CPU_HZ, ends);
            let (data, broken) = heard(&[(byte, baud)], u.line_baud().unwrap_or(0));
            if broken { u.framing_error(); }
            self.bus.uart_line_input(n, &data);
            self.ports.ports[i].heard |= !data.is_empty();
            *self.bus.irq_dirty() = true;
        }
    }

    /// What the chip sent reaches the host. The chip's own USB comes with the console
    /// (`port_console`).
    fn port_receive(&mut self, i: usize) {
        let p = &self.ports.ports[i];
        if !p.open { return; }
        match p.link {
            SerialLink::Uart(n) => {
                let sent = self.bus.uart(n).map(|u| u.take_line()).unwrap_or_default();
                if sent.is_empty() { return; }
                p.host.send(heard(&sent, p.baud).0);
                if p.heard && !p.answered { self.ports.ports[i].answered = true; self.set_rounds(); }
            }
            SerialLink::Usb => self.drain_console(),
        }
    }

    /// The console's streams on their way (USB, UART0 to 2): what the chip's own USB sent goes to
    /// the program at that port. Text of a download is for that program alone: the console does
    /// not show the packets.
    pub(super) fn port_console(&mut self, streams: &mut [Vec<u8>; 4]) {
        if !self.port_in_use() { return; }
        let download = self.in_download_mode();
        for p in self.ports.ports.iter().filter(|p| p.open) {
            let n = match p.link { SerialLink::Usb => 0, SerialLink::Uart(n) => n + 1 };
            let Some(s) = streams.get_mut(n) else { continue };
            if n == 0 { p.host.send(s.clone()); }
            if download { s.clear(); }
        }
    }

    /// Before a reset: what the chip has sent so far is on its way.
    pub(super) fn port_flush(&mut self) { for i in 0..self.ports.ports.len() { self.port_receive(i); } }
}

#[cfg(test)]
mod tests {
    use super::heard;

    #[test]
    fn a_receiver_at_another_rate_hears_garbage() {
        assert_eq!(heard(&[(0x55, 115200), (0xc0, 115273)], 115200), (vec![0x55, 0xc0], false));
        // half the rate: one frame for two of the sender's
        let (slow, _) = heard(&[(0x55, 115200)], 57600);
        assert!(slow.len() == 1 && slow[0] != 0x55, "{slow:?}");
        // eight times the rate: zeros between the ones, and no stop bit in a run of them
        let (fast, broken) = heard(&[(0x00, 115200)], 921600);
        assert!(broken && !fast.is_empty() && fast.iter().all(|&b| b == 0), "{fast:?}");
        assert_eq!(heard(&[(1, 9600)], 0).0, Vec::<u8>::new());
    }
}
