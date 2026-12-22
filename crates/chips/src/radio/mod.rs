//! Radios on SPI, UART or USB beside the SoC's own (LoRa transceivers, cellular modems and
//! dongles). The directories with only a README document parts without a model.
pub mod ml307;
pub mod nt26;
pub mod rndis_4g;
pub mod sx1262;

use std::collections::VecDeque;

/// A part on one of the SoC's UARTs (a cellular modem): it hears what the SoC sends on its RX
/// line and answers on its TX line, each byte at the baud rate it runs at.
pub trait UartPart: Send + emu_snap::Snap {
    /// A byte the SoC sent at `baud` (None while its UART has no clock), complete at `now_us`.
    fn receive(&mut self, byte: u8, baud: Option<u32>, now_us: u64);
    /// What the part has put on its TX line by `now_us`: the bytes, and the baud they went at.
    fn transmit(&mut self, now_us: u64) -> Option<(u32, Vec<u8>)>;
    /// Its supply came up or went away.
    fn set_powered(&mut self, _on: bool, _now_us: u64) {}
    /// Its control lines: the part's name for each, and whether the part drives it.
    fn line_names(&self) -> &'static [(&'static str, bool)] { &[] }
    /// A control input of the part that a SoC output drives (DTR, a handshake's MRDY) changed.
    fn line_in(&mut self, _name: &'static str, _level: bool, _now_us: u64) {}
    /// Changes of the part's own output lines (RI, a handshake's SRDY) since the last call: the
    /// line, its level and the µs it changed at (which may lie ahead, as the end of a pulse).
    fn lines_out(&mut self, _now_us: u64) -> Vec<(&'static str, bool, u64)> { Vec::new() }
    /// The network a modem reaches (the operator's), for the emulator to give a way out to the
    /// host's network.
    fn network(&mut self) -> Option<&mut world::net::VirtualNet> { None }
    /// Print what it is doing (`--debug modem`).
    fn set_debug(&mut self, _on: bool) {}
    /// One line for the end of a run.
    fn summary(&self) -> String { String::new() }
}
emu_snap::snap_dyn!(dyn UartPart, dyn UartPart + Send);

/// A part on the SoC's USB pins (a cellular dongle): the device side of the bus
/// (`esp_periph::UsbPort`), which the SoC's USB controller in host mode drives.
pub trait UsbPart: esp_periph::UsbPort + Send + emu_snap::Snap {
    /// Its supply (VBUS) came up or went away.
    fn set_powered(&mut self, _on: bool) {}
    /// The network it reaches (the operator's), for the emulator to give a way out to the
    /// host's network.
    fn network(&mut self) -> Option<&mut world::net::VirtualNet> { None }
    /// Print what it is doing (`--debug modem`).
    fn set_debug(&mut self, _on: bool) {}
    /// One line for the end of a run.
    fn summary(&self) -> String { String::new() }
}
emu_snap::snap_dyn!(dyn UsbPart, dyn UsbPart + Send);

/// A UART transmitter's line: bytes queued go out one after another, each taking 10 bit times
/// (8N1) at the baud rate it was queued at; `due` hands over those complete by then.
#[derive(Default, emu_snap::Snap)]
pub struct TxLine {
    /// (ns the byte is complete at, the byte, its baud)
    bytes: VecDeque<(u64, u8, u32)>,
    /// when the line is free again, ns
    free_ns: u64,
}
impl TxLine {
    /// Queue `data` at `baud`, starting no earlier than `at_us`.
    pub fn send(&mut self, at_us: u64, baud: u32, data: &[u8]) {
        let bit_ns = 1_000_000_000 / baud.max(1) as u64;
        let mut t = self.free_ns.max(at_us * 1000);
        for &b in data { t += 10 * bit_ns; self.bytes.push_back((t, b, baud)); }
        self.free_ns = t;
    }
    /// The bytes complete by `now_us` that went at one baud rate (the rest stay for the next call).
    pub fn due(&mut self, now_us: u64) -> Option<(u32, Vec<u8>)> {
        let now = now_us * 1000;
        let &(t, _, baud) = self.bytes.front()?;
        if t > now { return None; }
        let mut out = Vec::new();
        while let Some(&(t, b, bd)) = self.bytes.front() {
            if t > now || bd != baud { break; }
            out.push(b);
            self.bytes.pop_front();
        }
        Some((baud, out))
    }
    pub fn is_empty(&self) -> bool { self.bytes.is_empty() }
    pub fn clear(&mut self) { self.bytes.clear(); }
}
