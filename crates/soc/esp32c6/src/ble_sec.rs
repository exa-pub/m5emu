//! The BLE controller's block cipher in the modem (0x600A9400..0x600A94FF): AES-128 on one 16-byte
//! block that the engine fetches from memory and writes back, the hardware behind NimBLE's
//! `ble_hw_encrypt_block` (the `e` function of the Bluetooth core spec: random-address
//! resolution, pairing). There is no register documentation; the layout was read off
//! `r_ble_hw_encrypt_block` of ESP-IDF v5.5's BLE controller (commit 35fe65f, linked into the
//! `bleprph` example built for the C6):
//!
//! - `+0x10..+0x1C` the key, its bytes in memory order (byte 0 lowest in `+0x10`);
//! - `+0x20` the address of the plaintext block, `+0x24` where the ciphertext goes;
//! - `+0x08` = 1 and `+0x0C` = 16 (taken as ECB, one block), `+0xB8` |= 3 (interrupts, unused);
//! - `+0x04` = 1 starts it; the controller spins until `+0xC4` reads non-zero.
//!
//! The same block holds the controller's resolving-list search (`r_ble_hw_resolv_list_search`,
//! read off the C5's controller, where the block sits at 0x600A9800): `+0x88` the address to
//! resolve, `+0x8C` the number of list entries (bits 19:0), `+0x80` = 1 starts it, `+0xBC` bit 2
//! reports done, `+0xA8` non-zero means found (then `+0xA4`/`+0xA0` say which entry). The model
//! finds nothing: right for the empty list a controller starts with; a filled list would need
//! the entries' layout, which is not known (a **guess** and a gap).
//!
//! The arrays are used as AES's own byte order (the controller hands NimBLE's big-endian
//! `ble_encryption_block` through unchanged). **Guesses**: the mode and length fields beyond the
//! values this controller writes, and that `+0xC4` clears when the next block starts.
use esp_periph::sdmmc::DmaMemory;
use esp_periph::{Device, RegRam, WriteEffect};

const START: u32 = 0x04;
const KEY: u32 = 0x10;
const SRC: u32 = 0x20;
const DST: u32 = 0x24;
const DONE: u32 = 0xc4;
const RESOLVE_START: u32 = 0x80;
const RESOLVE_FOUND: u32 = 0xa8;
const RESOLVE_STATUS: u32 = 0xbc;
const RESOLVE_DONE: u32 = 1 << 2;

#[derive(Default, emu_snap::Snap)]
pub struct BleSec { ram: RegRam, pub pending: bool, pub blocks: u64 }

impl BleSec {
    pub fn new() -> Self { Self::default() }
    /// A register the block cipher or the resolving-list search uses.
    fn modelled(off: u32) -> bool { matches!(off, START | SRC | DST | DONE | RESOLVE_START | RESOLVE_FOUND | RESOLVE_STATUS) || (KEY..KEY + 16).contains(&off) }
    /// Run a started block through memory.
    pub fn run(&mut self, mem: &mut dyn DmaMemory) {
        if !std::mem::take(&mut self.pending) { return; }
        let mut key = [0u8; 16];
        for i in 0..4 { key[4 * i..4 * i + 4].copy_from_slice(&self.ram.read(KEY + 4 * i as u32).to_le_bytes()); }
        let mut block = [0u8; 16];
        if mem.read(self.ram.read(SRC), &mut block) {
            let out = esp_periph::crypto::aes_block(&key, &block, false);
            mem.write(self.ram.read(DST), &out);
        }
        self.blocks += 1;
        self.ram.write(DONE, 1);
    }
}

impl Device for BleSec {
    fn read(&mut self, off: u32) -> u32 { if Self::modelled(off) { self.ram.read(off) } else { self.ram.fallback_read(off) } }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        if off == START && v & 1 != 0 { self.pending = true; self.ram.write(DONE, 0); }
        if off == RESOLVE_START && v & 1 != 0 {
            self.ram.write(RESOLVE_FOUND, 0);
            let st = self.ram.read(RESOLVE_STATUS);
            self.ram.write(RESOLVE_STATUS, st | RESOLVE_DONE);
        }
        if Self::modelled(off) { self.ram.write(off, v) } else { self.ram.fallback_write(off, v) }
        WriteEffect::NONE
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Ram(Vec<u8>);
    impl DmaMemory for Ram {
        fn read(&mut self, a: u32, b: &mut [u8]) -> bool { let a = a as usize; b.copy_from_slice(&self.0[a..a + b.len()]); true }
        fn write(&mut self, a: u32, d: &[u8]) -> bool { let a = a as usize; self.0[a..a + d.len()].copy_from_slice(d); true }
    }
    /// FIPS-197 appendix C.1: AES-128 of 00112233..ff under 00010203..0f.
    #[test]
    fn one_block_through_memory() {
        let mut m = Ram(vec![0; 0x100]);
        for i in 0..16 { m.0[0x10 + i] = (i as u8) * 0x11; }
        let mut s = BleSec::new();
        for w in 0..4u32 { s.write(KEY + 4 * w, u32::from_le_bytes([4 * w as u8, 4 * w as u8 + 1, 4 * w as u8 + 2, 4 * w as u8 + 3])); }
        s.write(SRC, 0x10); s.write(DST, 0x40); s.write(START, 1);
        assert_eq!(s.read(DONE), 0);
        s.run(&mut m);
        assert_eq!(s.read(DONE), 1);
        assert_eq!(&m.0[0x40..0x50], &[0x69, 0xc4, 0xe0, 0xd8, 0x6a, 0x7b, 0x04, 0x30, 0xd8, 0xcd, 0xb7, 0x80, 0x70, 0xb4, 0xc5, 0x5a]);
        s.write(RESOLVE_START, 1);
        assert_eq!((s.read(RESOLVE_STATUS) & RESOLVE_DONE, s.read(RESOLVE_FOUND)), (RESOLVE_DONE, 0));
    }
}
