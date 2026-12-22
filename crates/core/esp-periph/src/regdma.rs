//! The PAU's REGDMA (C5, C6, P4, S31): copies peripheral registers to memory and back along a linked
//! list, which ESP-IDF's sleep retention builds (`esp_hw_support/sleep_retention.c`) and starts
//! itself (`pau_regdma_trigger_*_link_*`) or leaves to the PMU at sleep and wake-up. Registers from
//! `soc/pau_reg.h`, list nodes from `soc/regdma.h` (`regdma_link_head_t` and the bodies after it).
//!
//! Not modelled: the PMU's own starts (a sleep here loses no register, see `pmu`), the ETM's, and time:
//! a list runs at once, and a WAIT node takes its condition as met.
use crate::{Device, RegRam, WriteEffect};

/// Where the PAU of a chip has its fields.
#[derive(Clone, Copy, emu_snap::Snap)]
pub struct PauLayout {
    /// the width of REGDMA_CONF.LINK_SEL [5..]; START_MAC, TO_MEM_MAC and SEL_MAC follow it
    pub sel_bits: u32,
    /// INT_ENA, RAW, CLR, ST
    pub int: u32,
    /// LINK_n_ADDR (0..3) and LINK_MAC_ADDR from 0x0c; without them the list's address is the LP domain's
    pub links: bool,
    /// the `next` pointers of a branch node (`SOC_PM_PAU_LINK_NUM`)
    pub entries: u32,
}
pub const PAU_C6: PauLayout = PauLayout { sel_bits: 2, int: 0x38, links: true, entries: 4 };
pub const PAU_P4: PauLayout = PauLayout { sel_bits: 2, int: 0x30, links: true, entries: 4 };
pub const PAU_C5: PauLayout = PauLayout { sel_bits: 4, int: 0x18, links: false, entries: 5 };

/// The registers and memory a list reaches, a word at a time.
pub trait Words {
    fn load(&mut self, addr: u32) -> u32;
    fn store(&mut self, addr: u32, v: u32);
}
impl<B: emu_core::Bus> Words for B {
    fn load(&mut self, addr: u32) -> u32 { self.read32_unpriced(addr).unwrap_or(0) }
    fn store(&mut self, addr: u32, v: u32) { let _ = self.write32_unpriced(addr, v); }
}

const START: u32 = 1 << 3;
const TO_MEM: u32 = 1 << 4;
const DONE: u32 = 1 << 0;
/// The most nodes a list may have before it is taken for a loop.
const NODES: usize = 4096;

#[derive(emu_snap::Snap)]
pub struct Pau { ram: RegRam, layout: PauLayout, int_raw: u32, /** entry, to memory */ started: Option<(u32, bool)> }

impl Pau {
    pub fn new(layout: PauLayout) -> Self { Pau { ram: RegRam::new(), layout, int_raw: 0, started: None } }
    /// A list software started, for the bus to `run`: its entry and direction, and its head (that of
    /// `lp_link`, the LP domain's register, where the PAU has none).
    pub fn take_start(&mut self, lp_link: u32) -> Option<(u32, bool, u32)> {
        let (entry, to_mem) = self.started.take()?;
        self.int_raw |= DONE;
        Some((entry, to_mem, if self.layout.links { self.ram.read(0x0c + 4 * entry) } else { lp_link }))
    }
    pub fn layout(&self) -> PauLayout { self.layout }
}

/// Walk a list: every node not skipped in this direction copies its registers (CONTINUOUS, ADDR_MAP:
/// those the 128-bit map has set) or writes one under a mask (WRITE).
pub fn run(w: &mut impl Words, l: PauLayout, entry: u32, to_mem: bool, head: u32) {
    let mut at = head;
    for _ in 0..NODES {
        if at == 0 { return; }
        let h = w.load(at);
        let (length, mode, branch) = (h & 0x3ff, h >> 16 & 0xf, h >> 28 & 1 != 0);
        let body = at + 4 + if branch { 4 * l.entries } else { 4 };
        if h >> if to_mem { 30 } else { 29 } & 1 == 0 {
            let (regs, mem) = (w.load(body + if to_mem { 0 } else { 4 }), w.load(body + 8));
            match mode {
                0 | 1 => {
                    let mut left = length;
                    let mut n = 0;
                    for i in 0..if mode == 1 { 128 } else { length } {
                        if left == 0 { break; }
                        if mode == 1 && w.load(body + 12 + 4 * (i / 32)) >> (i % 32) & 1 == 0 { continue; }
                        let (r, m) = (regs + 4 * i, mem + 4 * n);
                        if to_mem { let v = w.load(r); w.store(m, v); } else { let v = w.load(m); w.store(r, v); }
                        n += 1;
                        left -= 1;
                    }
                }
                2 => {
                    let (reg, value, mask) = (w.load(body), w.load(body + 4), w.load(body + 8));
                    let old = w.load(reg);
                    w.store(reg, old & !mask | value & mask);
                }
                _ => {}
            }
        }
        if h >> 31 != 0 { return; }
        at = w.load(at + 4 + if branch { 4 * entry.min(l.entries - 1) } else { 0 });
    }
}

impl Device for Pau {
    fn read(&mut self, off: u32) -> u32 {
        let i = self.layout.int;
        match off {
            o if o == i => self.ram.read(o),
            o if o == i + 4 => self.int_raw,
            o if o == i + 8 => 0,
            o if o == i + 12 => self.int_raw & self.ram.read(i),
            0x00 => self.ram.read(off),
            0x0c..=0x1c if self.layout.links => self.ram.read(off),
            _ => self.ram.fallback_read(off),
        }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        let (l, i) = (self.layout, self.layout.int);
        match off {
            0x00 => {
                let mac = 5 + l.sel_bits;
                if v & START != 0 { self.started = Some((v >> 5 & ((1 << l.sel_bits) - 1), v & TO_MEM != 0)); }
                if v >> mac & 1 != 0 { self.started = Some((4, v >> (mac + 1) & 1 != 0)); }
                self.ram.write(off, v & !(7 | START | 1 << mac));
            }
            o if o == i => self.ram.write(o, v),
            o if o == i + 8 => self.int_raw &= !v,
            o if o == i + 4 || o == i + 12 => {}
            0x0c..=0x1c if l.links => self.ram.write(off, v),
            _ => self.ram.fallback_write(off, v),
        }
        WriteEffect::NONE
    }
    fn irq_sources(&self) -> u64 { (self.int_raw & self.ram.read(self.layout.int) != 0) as u64 }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Default)]
    struct Regs(std::collections::HashMap<u32, u32>);
    impl Regs { fn insert(&mut self, a: u32, v: u32) { self.0.insert(a, v); } }
    impl Words for Regs {
        fn load(&mut self, a: u32) -> u32 { self.0.get(&a).copied().unwrap_or(0) }
        fn store(&mut self, a: u32, v: u32) { self.insert(a, v); }
    }

    /// A list as `regdma_link.c` builds it: a map of two registers, a branch node, a masked write
    /// skipped in backup.
    #[test]
    fn a_list_saves_and_restores_the_registers_it_names() {
        let mut m = Regs::default();
        let put = |m: &mut Regs, at: u32, w: &[u32]| for (i, &v) in w.iter().enumerate() { m.insert(at + 4 * i as u32, v); };
        put(&mut m, 0x100, &[2 | 1 << 16, 0x200, 0x9000, 0x9000, 0x800, 0b1001, 0, 0, 0]);
        put(&mut m, 0x200, &[2 | 1 << 28, 0x300, 0x100, 0x100, 0x100, 0x9100, 0x9100, 0x808]);
        put(&mut m, 0x300, &[2 << 16 | 1 << 30 | 1 << 31, 0, 0x9200, 0xff, 0x0f]);
        put(&mut m, 0x9000, &[1, 2, 3, 4]);
        put(&mut m, 0x9100, &[5, 6]);
        m.insert(0x9200, 0xf0);
        run(&mut m, PAU_C6, 0, true, 0x100);
        assert_eq!([0x800, 0x804, 0x808, 0x80c].map(|a| m.load(a)), [1, 4, 5, 6]);
        assert_eq!(m.load(0x9200), 0xf0, "skipped in backup");
        for a in [0x9000, 0x900c, 0x9100, 0x9104] { m.insert(a, 0); }
        run(&mut m, PAU_C6, 0, false, 0x100);
        assert_eq!([0x9000, 0x9004, 0x900c, 0x9100, 0x9104, 0x9200].map(|a| m.load(a)), [1, 2, 4, 5, 6, 0xff]);
    }

    #[test]
    fn a_start_names_the_entry_and_is_done_at_once() {
        let mut p = Pau::new(PAU_C6);
        p.write(0x14, 0x4080_0000);
        p.write(0x00, START | TO_MEM | 2 << 5);
        assert_eq!(p.take_start(0), Some((2, true, 0x4080_0000)));
        assert_eq!(p.read(0x3c), DONE);
        p.write(0x40, DONE);
        assert_eq!((p.read(0x3c), p.take_start(0)), (0, None));
    }
}
