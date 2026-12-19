use crate::device::{Device, WriteEffect};

/// Generic 4 KiB register block backed by RAM: what a device we only need to "accept" is, and the
/// fallback behind every modelled device's unhandled offsets.
///
/// It remembers who last wrote each word: the device itself (`write`: a preset or a register it
/// models through this storage) or the firmware through the fallback (`fallback_write`). A
/// fallback read of a word the device never wrote is completed by the SoC's register description
/// (`mmio::read32`): a word nobody wrote reads its reset value, a word the firmware wrote keeps
/// its read-only bits at reset and reads its write-only and reserved bits as 0.
#[derive(Clone, emu_snap::Snap)]
pub struct RegRam {
    pub regs: Vec<u32>,
    /// one bit per word: written by the device
    by_device: [u32; 32],
    /// one bit per word: written by the firmware through the fallback
    by_firmware: [u32; 32],
}
impl RegRam {
    pub fn new() -> Self { RegRam { regs: vec![0; 1024], by_device: [0; 32], by_firmware: [0; 32] } }
    pub fn read(&self, off: u32) -> u32 { self.regs[((off & 0xfff) >> 2) as usize] }
    pub fn write(&mut self, off: u32, v: u32) {
        let i = ((off & 0xfff) >> 2) as usize;
        self.regs[i] = v;
        self.by_device[i / 32] |= 1 << (i % 32);
    }
    /// `read` from the arm of a device's `read` that no register it models matched: the access is
    /// reported by `--log-periph` and completed from the register description (`mmio::unmodelled`).
    pub fn fallback_read(&self, off: u32) -> u32 {
        let i = ((off & 0xfff) >> 2) as usize;
        let (dev, fw) = (self.by_device[i / 32] >> (i % 32) & 1 != 0, self.by_firmware[i / 32] >> (i % 32) & 1 != 0);
        crate::mmio::unmodelled_as(if dev { crate::mmio::Fallback::Device } else if fw { crate::mmio::Fallback::Firmware } else { crate::mmio::Fallback::Untouched });
        self.regs[i]
    }
    /// `write` from the arm of a device's `write` that no register it models matched.
    pub fn fallback_write(&mut self, off: u32, v: u32) {
        crate::mmio::unmodelled();
        let i = ((off & 0xfff) >> 2) as usize;
        self.regs[i] = v;
        self.by_firmware[i / 32] |= 1 << (i % 32);
        self.by_device[i / 32] &= !(1 << (i % 32));
    }
}
impl Default for RegRam { fn default() -> Self { Self::new() } }
/// A block mounted as plain storage is accepted, not modelled: every access is reported.
impl Device for RegRam {
    fn read(&mut self, off: u32) -> u32 { self.fallback_read(off) }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { self.fallback_write(off, v); WriteEffect::NONE }
}
