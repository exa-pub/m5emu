//! Stub of the Semtech SX1262 LoRa transceiver: its SPI command interface answers what drivers
//! need to find and set up the chip; no radio is modelled (nothing is sent or received).
//!
//! From the datasheet (DS_SX1261-2, rev. 2.1, §13 "List of commands") and RadioLib's SX126x
//! driver: every command is an opcode followed by its parameters while NSS is low; the chip
//! shifts out its status byte (bits 6:4 the chip mode, bits 3:1 the command status) on the bytes
//! that carry no data. ReadRegister (1Dh, address, NOP, data…) and WriteRegister (0Dh) reach a
//! 4 KiB register space whose version string at 0320h RadioLib reads to find the chip
//! ("SX1261 V2D 2D02", which the SX1262 reports too); ReadBuffer (1Eh) and WriteBuffer (0Eh) the
//! 256-byte data buffer; GetPacketType (11h) answers what SetPacketType (8Ah) set; GetIrqStatus
//! (12h), GetDeviceErrors (17h) answer 0. SetStandby (80h), SetSleep (84h), SetFs (C1h), SetTx
//! (83h) and SetRx (82h) change the chip mode the status reports; every other command is taken
//! and does nothing.
//!
//! Guesses: BUSY is low at once after each command (the chip is never busy); the command status
//! reads 2 ("data available") after a read and 1 otherwise; TX and RX never complete (no IRQ).
use crate::SpiDevice;
use std::collections::HashMap;

/// The version string at 0320h, as RadioLib expects it (`RADIOLIB_SX1261_CHIP_TYPE`).
pub const VERSION: &[u8] = b"SX1261 V2D 2D02\0";

#[derive(emu_snap::Snap)]
pub struct Sx1262 {
    regs: HashMap<u16, u8>,
    buffer: [u8; 256],
    /// bits 6:4 of the status: 2 STBY_RC, 3 STBY_XOSC, 4 FS, 5 RX, 6 TX; 0 while asleep
    mode: u8,
    packet_type: u8,
    /// the command being shifted in, and how many bytes of it have passed
    cmd: Vec<u8>,
    pub commands: u64,
}
impl Default for Sx1262 { fn default() -> Self { Self::new() } }

impl Sx1262 {
    pub fn new() -> Self {
        let mut regs = HashMap::new();
        for (i, &b) in VERSION.iter().enumerate() { regs.insert(0x0320 + i as u16, b); }
        // LoRa sync word 0x1424 (private network), datasheet §13.4.1
        regs.insert(0x0740, 0x14); regs.insert(0x0741, 0x24);
        Sx1262 { regs, buffer: [0; 256], mode: 2, packet_type: 0, cmd: Vec::new(), commands: 0 }
    }
    fn status(&self, data: bool) -> u8 { self.mode << 4 | (if data { 2 } else { 1 }) << 1 }
    /// What the chip shifts out for byte `i` of the command now running, which has just taken
    /// `b`, and what it does with it.
    fn byte(&mut self, i: usize, b: u8) -> u8 {
        self.cmd.push(b);
        let op = self.cmd[0];
        let addr = |c: &Vec<u8>| ((c[1] as u16) << 8) | c[2] as u16;
        match (op, i) {
            (0x1d, n) if n >= 4 => { let a = addr(&self.cmd).wrapping_add((n - 4) as u16); *self.regs.get(&a).unwrap_or(&0) }
            (0x0d, n) if n >= 3 => { let a = addr(&self.cmd).wrapping_add((n - 3) as u16); self.regs.insert(a & 0x0fff, b); self.status(false) }
            (0x1e, n) if n >= 3 => self.buffer[(self.cmd[1] as usize + n - 3) & 0xff],
            (0x0e, n) if n >= 2 => { self.buffer[(self.cmd[1] as usize + n - 2) & 0xff] = b; self.status(false) }
            (0x11, 2) => self.packet_type,
            (0x8a, 1) => { self.packet_type = b; self.status(false) }
            (0x80, 1) => { self.mode = if b & 1 != 0 { 3 } else { 2 }; self.status(false) }
            (0x84, 0) => { self.mode = 0; self.status(false) }
            (0xc1, 0) => { self.mode = 4; self.status(false) }
            (0x83, 0) => { self.mode = 6; self.status(false) }
            (0x82, 0) => { self.mode = 5; self.status(false) }
            (0x12 | 0x17 | 0x13 | 0x14 | 0x15 | 0x10, n) if n >= 2 => 0,
            (0x1d | 0x1e | 0x11 | 0x12 | 0x13 | 0x14 | 0x15 | 0x17 | 0xc0, _) => self.status(true),
            _ => self.status(false),
        }
    }
}

impl SpiDevice for Sx1262 {
    fn transfer(&mut self, tx: &[u8], rx_len: usize, full_duplex: bool) -> Vec<u8> {
        let mut out: Vec<u8> = tx.iter().map(|&b| { let i = self.cmd.len(); self.byte(i, b) }).collect();
        if !full_duplex {
            out.clear();
            for _ in 0..rx_len { let i = self.cmd.len(); out.push(self.byte(i, 0)); }
        }
        out.truncate(rx_len);
        out
    }
    fn deselect(&mut self) { if !self.cmd.is_empty() { self.commands += 1; } self.cmd.clear(); if self.mode == 0 { self.mode = 2; } }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn xfer(r: &mut Sx1262, tx: &[u8]) -> Vec<u8> { let v = r.transfer(tx, tx.len(), true); r.deselect(); v }

    /// RadioLib's SX126x::findChip: ReadRegister 0320h, 16 bytes, after the address and a NOP.
    #[test]
    fn radiolib_finds_the_chip_by_its_version_string() {
        let mut r = Sx1262::new();
        let mut tx = vec![0x1d, 0x03, 0x20, 0x00];
        tx.extend([0u8; 16]);
        let rx = xfer(&mut r, &tx);
        assert_eq!(&rx[4..10], b"SX1261");
        assert!(rx[1] != 0 && rx[1] != 0xff, "a status byte RadioLib takes for a chip");
    }

    #[test]
    fn registers_and_packet_type_read_back_and_standby_shows_in_the_status() {
        let mut r = Sx1262::new();
        xfer(&mut r, &[0x0d, 0x07, 0x40, 0x34, 0x44]);
        assert_eq!(&xfer(&mut r, &[0x1d, 0x07, 0x40, 0, 0, 0])[4..], &[0x34, 0x44]);
        xfer(&mut r, &[0x8a, 0x01]);
        assert_eq!(xfer(&mut r, &[0x11, 0, 0])[2], 0x01);
        xfer(&mut r, &[0x80, 0x01]);
        assert_eq!(xfer(&mut r, &[0xc0, 0])[1] >> 4 & 7, 3, "STBY_XOSC");
    }
}
