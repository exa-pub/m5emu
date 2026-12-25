//! USB Serial/JTAG controller: the console on every module with a USB port, and the lines of its
//! serial port (DTR, RTS), with which the host resets the chip and picks how it boots.
use crate::device::{Device, WriteEffect};
use crate::regram::RegRam;
use emu_core::ClockDomain;

// ------------------------------------------------------------------ USB Serial/JTAG
/// the USB full-speed bulk packet size the Serial/JTAG device presents to the host
pub const USB_PACKET: usize = 64;

#[derive(emu_snap::Snap)]
pub struct UsbSerialJtag {
    pub connected: bool,          // emulate a host: SOF every 1 ms
    sof_period: u64,
    pub dbg: bool,
    pub sof_count: u64,
    sof_acc: u64,
    pub tx_fifo: Vec<u8>,         // bytes written since last WR_DONE
    pub tx_out: Vec<u8>,          // flushed bytes for the host
    pub rx: std::collections::VecDeque<u8>,
    pub int_raw: u32, pub int_ena: u32, pub conf0: u32,
    /// host bytes not yet in the FIFO, one USB packet each
    pub rx_packets: std::collections::VecDeque<Vec<u8>>,
    /// DTR and RTS as the host's last SET_CONTROL_LINE_STATE left them, and the download mode flag
    /// they set and clear
    pub dtr: bool, pub rts: bool, pub download: bool,
    /// the chip shows the lines to software (CHIP_RST, from the C5 and C6 on)
    line_registers: bool,
    ram: RegRam,
}
/// USB_SERIAL_JTAG_CHIP_RST: RTS and DTR (read only) and USB_UART_CHIP_RST_DIS (ESP32-C6 TRM v1.2,
/// register 32.7).
const CHIP_RST: u32 = 0x4c;
const CHIP_RST_DIS: u32 = 1 << 2;
const INT_RTS_CHG: u32 = 1 << 12;
const INT_DTR_CHG: u32 = 1 << 13;
impl UsbSerialJtag {
    pub fn new(cpu_hz: u64) -> Self { UsbSerialJtag { sof_period: cpu_hz / 4000, connected: true, dbg: false, sof_count: 0, sof_acc: 0, tx_fifo: Vec::new(), tx_out: Vec::new(), rx_packets: Default::default(), rx: Default::default(), int_raw: 0, int_ena: 0, conf0: 0, dtr: false, rts: false, download: false, line_registers: false, ram: RegRam::new() } }
    /// With CHIP_RST and the interrupts of the lines' changes.
    pub fn with_line_registers(mut self) -> Self { self.line_registers = true; self }
    /// The host's end survives a reset of the chip's core, `old` being the controller before it:
    /// the cable stays, and so do the lines and the download flag (they are what makes the reset
    /// one into download mode). A power-on starts the USB device anew.
    pub fn keep_host(&mut self, old: &Self, power_on: bool) {
        self.connected = old.connected;
        if !power_on { (self.dtr, self.rts, self.download) = (old.dtr, old.rts, old.download); }
    }
    /// The host's SET_CONTROL_LINE_STATE; true when it resets the chip. ESP32-S3 TRM v1.8, table
    /// 33.3-2 (the same on every chip that has the controller), RTS and DTR: 0 0 clears the download
    /// mode flag, 0 1 sets it, 1 0 resets the chip, 1 1 does nothing.
    pub fn host_lines(&mut self, dtr: bool, rts: bool) -> bool {
        if !self.connected || (dtr, rts) == (self.dtr, self.rts) { return false; }
        if self.line_registers { self.int_raw |= if dtr != self.dtr { INT_DTR_CHG } else { 0 } | if rts != self.rts { INT_RTS_CHG } else { 0 }; }
        (self.dtr, self.rts) = (dtr, rts);
        if self.line_registers && self.ram.read(CHIP_RST) & CHIP_RST_DIS != 0 { return false; }
        match (rts, dtr) { (false, on) => { self.download = on; false } (true, dtr) => !dtr }
    }
    /// advance by CPU cycles; raise SOF interrupt every 1 ms of emulated time
    pub fn tick(&mut self, cycles: u64) { if !self.connected { return; } self.sof_acc += cycles; if self.sof_acc >= self.sof_period { self.sof_acc -= self.sof_period; self.int_raw |= 1 << 1; if self.dbg { self.sof_count += 1; } } /* 4x per tick: HWCDC's tick hook clears it each tick */ }
    /// CPU cycles until `tick` raises the next SOF (0: at the next tick), while a host is attached.
    pub fn cycles_until_sof(&self) -> Option<u64> { self.connected.then(|| self.sof_period.saturating_sub(self.sof_acc)) }
    pub fn read(&mut self, off: u32) -> u32 {
        match off {
            0x0 => { let b = self.rx.pop_front().map(|b| b as u32).unwrap_or(0); self.present_packet(); b }
            0x4 => (1 << 1) | if self.rx.is_empty() { 0 } else { 1 << 2 },
            0x8 => { if self.dbg { eprintln!("[usb] int_raw read -> {:#x}", self.raw()); } self.raw() }
            0xc => { if self.dbg { eprintln!("[usb] int_st read -> {:#x} (ena {:#x})", self.raw() & self.int_ena, self.int_ena); } self.raw() & self.int_ena }
            0x10 => self.int_ena,
            0x18 => self.conf0,
            CHIP_RST if self.line_registers => self.ram.read(CHIP_RST) & CHIP_RST_DIS | (self.dtr as u32) << 1 | self.rts as u32,
            _ => self.ram.fallback_read(off),
        }
    }
    pub fn write(&mut self, off: u32, v: u32) {
        match off {
            0x0 => { self.tx_fifo.push(v as u8); if self.tx_fifo.len() >= 64 { self.flush(); } }
            0x4 => if v & 1 != 0 { self.flush(); },
            0x10 => { if self.dbg && v != self.int_ena { eprintln!("[usb] int_ena {:#x} -> {:#x} (raw {:#x}, fifo {} bytes)", self.int_ena, v, self.raw(), self.tx_fifo.len()); } self.int_ena = v }
            0x14 => { if self.dbg && v & !2 != 0 { eprintln!("[usb] int_clr {:#x} (raw before {:#x})", v, self.raw()); } self.int_raw &= !v; }
            0x18 => self.conf0 = v,
            _ => self.ram.fallback_write(off, v),
        }
    }
    /// Hand the FIFO's bytes to the host. Without a host (the transceiver switched to another
    /// controller) nobody reads the IN packets: on the chip they would stay in the FIFO; here they
    /// are dropped and the FIFO keeps reporting space, so that a driver that does not time out
    /// cannot hang on it.
    fn flush(&mut self) {
        if !self.connected { self.tx_fifo.clear(); return; }
        if self.dbg { eprintln!("[usb] flush {} bytes: {:?}", self.tx_fifo.len(), String::from_utf8_lossy(&self.tx_fifo)); } self.tx_out.extend_from_slice(&self.tx_fifo); self.tx_fifo.clear(); self.int_raw |= 1 << 3;
    }
    fn raw(&self) -> u32 { self.int_raw }
    /// Bytes from the host. The interface is USB: a transfer arrives as packets of at most 64
    /// bytes, and `SERIAL_OUT_RECV_PKT` is raised once per packet. Drivers rely on that —
    /// Arduino's HWCDC drains up to 64 bytes per interrupt and never polls the FIFO afterwards,
    /// so a single interrupt for a longer line left its tail stranded and the line's newline
    /// never arrived (found with a 66-byte JSON action; every committed script action is
    /// shorter). The bytes queue as packets and the next packet's interrupt follows the
    /// previous one being read out.
    pub fn host_input(&mut self, data: &[u8]) {
        for chunk in data.chunks(USB_PACKET) { self.rx_packets.push_back(chunk.to_vec()); }
        self.present_packet();
    }
    /// Move the next packet into the FIFO and raise RECV_PKT for it, once the FIFO is empty.
    fn present_packet(&mut self) {
        if self.rx.is_empty() { if let Some(p) = self.rx_packets.pop_front() { self.rx.extend(p); self.int_raw |= 1 << 2; } }
    }
    pub fn irq(&self) -> bool { self.raw() & self.int_ena != 0 }
}

impl Device for UsbSerialJtag {
    fn read(&mut self, off: u32) -> u32 { UsbSerialJtag::read(self, off) }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { UsbSerialJtag::write(self, off, v); WriteEffect::NONE }
    fn irq_sources(&self) -> u64 { self.irq() as u64 }
    fn clock(&self) -> Option<ClockDomain> { Some(ClockDomain::Cpu) }
    fn tick(&mut self, cycles: u64) { UsbSerialJtag::tick(self, cycles) }
    /// The next SOF, while its interrupt is enabled: a read of the raw bit has device time delivered.
    fn has_deadline(&self) -> bool { true }
    fn next_deadline(&self) -> Option<u64> { if self.int_ena & 1 << 1 != 0 { self.cycles_until_sof() } else { None } }
    fn debug(&mut self, on: bool) { self.dbg = on; }
}
