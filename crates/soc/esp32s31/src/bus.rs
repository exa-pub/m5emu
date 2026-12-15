//! ESP32-S31 memory map (`include/soc/soc.h`, `include/soc/ext_mem_defs.h`).
//!
//! Mask ROM at 0x2F80_0000 (320 KB), HP SRAM at 0x2F00_0000 (512 KB), LP RAM at 0x2E00_0000
//! (32 KB), flash at 0x4000_0000 and PSRAM at 0x5000_0000 through two 1024-entry MMUs of 64 KB
//! pages, programmed through the item registers of their MSPI0 (`SPI_MEM_C_MMU_ITEM_*` at
//! 0x2050_037C, `SPI_MEM_S_MMU_ITEM_*` at 0x2050_237C). An entry is laid out as on the P4: flash
//! valid with bit 12 and its page in bits 10:0, PSRAM bit 11 and 9:0 (`SOC_MMU_FLASH_VALID`,
//! `SOC_MMU_PSRAM_VALID`). Flash and PSRAM are also seen uncached, 0x6000_0000 and 0x7000_0000
//! higher (`SOC_NON_CACHEABLE_OFFSET_*`), which is the same memory here. The CPU's interrupt
//! controller (CLIC) is at 0x1080_0000, core-local; the cache controller at 0x2C00_0000.

use crate::periph::{Peripherals, CLIC_BASE, CLIC_END, PERIPH_BASE, PERIPH_END};
use riscv_rv32::bus::{Bus, Fault};

pub const ROM_LOW: u32 = 0x2F80_0000;
pub const ROM_HIGH: u32 = 0x2F85_0000;
pub const SRAM_LOW: u32 = 0x2F00_0000;
pub const SRAM_HIGH: u32 = 0x2F08_0000;
pub const LP_RAM_LOW: u32 = 0x2E00_0000;
pub const LP_RAM_HIGH: u32 = 0x2E00_8000;
pub const FLASH_LOW: u32 = 0x4000_0000;
pub const FLASH_HIGH: u32 = 0x4400_0000;
pub const PSRAM_LOW: u32 = 0x5000_0000;
pub const PSRAM_HIGH: u32 = 0x5400_0000;
pub const MMU_ENTRIES: usize = 1024;
pub const FLASH_VALID: u32 = 1 << 12;
pub const PSRAM_VALID: u32 = 1 << 11;
pub const FLASH_UNCACHED: u32 = 0x6000_0000;
pub const PSRAM_UNCACHED: u32 = 0x7000_0000;
/// The cache controller (`DR_REG_CACHE_BASE`).
pub const CACHE_BASE: u32 = 0x2C00_0000;
/// The CPU's trace, bus-monitor and memory-monitor blocks (`DR_REG_TRACE0_BASE`..
/// `DR_REG_MEM_MONITOR1_BASE`): registers that read back as written.
pub const DEBUG_BASE: u32 = 0x2D00_0000;
pub const DEBUG_END: u32 = 0x2D00_5000;
/// The MMU item registers of FLASH_SPI0 and PSRAM_MSPI0 (`SPI_MEM_C/S_MMU_ITEM_CONTENT/INDEX`).
const FLASH_MMU_CONTENT: u32 = 0x2050_037C;
const FLASH_MMU_INDEX: u32 = 0x2050_0380;
const PSRAM_MMU_CONTENT: u32 = 0x2050_237C;
const PSRAM_MMU_INDEX: u32 = 0x2050_2380;

pub struct SocBus {
    pub rom: Vec<u8>,
    pub sram: Vec<u8>,
    pub lp_ram: Vec<u8>,
    pub flash: Vec<u8>,
    pub psram: Vec<u8>,
    pub flash_mmu: Vec<u32>,
    pub psram_mmu: Vec<u32>,
    pub flash_mmu_index: u32,
    pub psram_mmu_index: u32,
    pub periph: Peripherals,
    pub board: esp_soc::Board,
    /// the core whose access this is (`Bus::note_core`): the CLIC is core-local
    pub core: usize,
    pub cycles: u64,
    pub last_fault: Option<(u32, bool)>,
    pub irq_dirty: bool,
    pub gpio_events: Option<Vec<(u64, u8, bool)>>,
    pub debug: esp_soc::DebugFlags,
    pub pc_hist: Option<std::collections::HashMap<u32, u64>>,
}

impl SocBus {
    pub fn new(flash_size: usize, psram_size: usize, mac: [u8; 6]) -> Self {
        SocBus {
            rom: vec![0; (ROM_HIGH - ROM_LOW) as usize], sram: vec![0; (SRAM_HIGH - SRAM_LOW) as usize],
            lp_ram: vec![0; (LP_RAM_HIGH - LP_RAM_LOW) as usize],
            flash: vec![0xff; flash_size], psram: vec![0; psram_size],
            flash_mmu: vec![0; MMU_ENTRIES], psram_mmu: vec![0; MMU_ENTRIES], flash_mmu_index: 0, psram_mmu_index: 0,
            periph: Peripherals::new(mac), board: Box::new(esp_soc::NoBoard), core: 0,
            cycles: 0, last_fault: None, irq_dirty: true, gpio_events: None, debug: Default::default(), pc_hist: None,
        }
    }

    pub fn attach_board_devices(&mut self) {
        for (bus, address, device) in self.board.i2c_devices() { match bus { 0 => self.periph.i2c.attach(address, device), 1 => self.periph.i2c1.attach(address, device), _ => {} } }
        for (pin, level) in self.board.input_levels() { self.irq_dirty |= self.periph.gpio_s31.g.set_input(pin, level); }
    }

    /// Where a byte lives: (buffer, offset, writable).
    fn resolve(&mut self, addr: u32) -> Option<(&mut Vec<u8>, usize, bool)> {
        let addr = match addr {
            0xA000_0000..=0xA3FF_FFFF => addr - FLASH_UNCACHED,
            0xC000_0000..=0xC3FF_FFFF => addr - PSRAM_UNCACHED,
            _ => addr,
        };
        match addr {
            SRAM_LOW..=0x2F07_FFFF => Some((&mut self.sram, (addr - SRAM_LOW) as usize, true)),
            FLASH_LOW..=0x43FF_FFFF => {
                let e = self.flash_mmu[((addr - FLASH_LOW) >> 16) as usize];
                if e & FLASH_VALID == 0 { return None; }
                let off = (((e & 0x7ff) as usize) << 16) | (addr & 0xffff) as usize;
                (off < self.flash.len()).then_some((&mut self.flash, off, false))
            }
            PSRAM_LOW..=0x53FF_FFFF => {
                let e = self.psram_mmu[((addr - PSRAM_LOW) >> 16) as usize];
                if e & PSRAM_VALID == 0 { return None; }
                let off = (((e & 0x3ff) as usize) << 16) | (addr & 0xffff) as usize;
                (off < self.psram.len()).then_some((&mut self.psram, off, true))
            }
            ROM_LOW..=0x2F84_FFFF => Some((&mut self.rom, (addr - ROM_LOW) as usize, false)),
            LP_RAM_LOW..=0x2E00_7FFF => Some((&mut self.lp_ram, (addr - LP_RAM_LOW) as usize, true)),
            _ => None,
        }
    }

    #[inline]
    fn is_periph(addr: u32) -> bool {
        (PERIPH_BASE..PERIPH_END).contains(&addr) || (CLIC_BASE..CLIC_END).contains(&addr) || (CACHE_BASE..CACHE_BASE + 0x1000).contains(&addr) || (DEBUG_BASE..DEBUG_END).contains(&addr)
    }

    fn periph_read(&mut self, addr: u32, size: u32) -> u32 {
        let a = addr & !3;
        let w = match a {
            CLIC_BASE..=0x1080_1FFF => self.periph.clic[self.core].read(a - CLIC_BASE),
            CACHE_BASE..=0x2C00_0FFF => self.periph.cache.read(a - CACHE_BASE),
            DEBUG_BASE..=0x2D00_4FFF => self.periph.debug_blocks.read(a - DEBUG_BASE),
            FLASH_MMU_CONTENT => self.flash_mmu[self.flash_mmu_index as usize % MMU_ENTRIES],
            FLASH_MMU_INDEX => self.flash_mmu_index,
            PSRAM_MMU_CONTENT => self.psram_mmu[self.psram_mmu_index as usize % MMU_ENTRIES],
            PSRAM_MMU_INDEX => self.psram_mmu_index,
            _ => self.periph.read32(a),
        };
        match size { 1 => (w >> ((addr & 3) * 8)) & 0xff, 2 => (w >> ((addr & 2) * 8)) & 0xffff, _ => w }
    }

    fn periph_write(&mut self, addr: u32, v: u32, size: u32) {
        let a = addr & !3;
        let old = if size == 4 { 0 } else { self.periph_read(a, 4) };
        let v = match size {
            4 => v,
            1 => { let sh = (addr & 3) * 8; (old & !(0xff << sh)) | ((v & 0xff) << sh) }
            _ => { let sh = (addr & 2) * 8; (old & !(0xffff << sh)) | ((v & 0xffff) << sh) }
        };
        match a {
            CLIC_BASE..=0x1080_1FFF => self.periph.clic[self.core].write(a - CLIC_BASE, v),
            CACHE_BASE..=0x2C00_0FFF => self.periph.cache.write(a - CACHE_BASE, v),
            DEBUG_BASE..=0x2D00_4FFF => self.periph.debug_blocks.write(a - DEBUG_BASE, v),
            FLASH_MMU_CONTENT => { let i = self.flash_mmu_index as usize % MMU_ENTRIES; self.flash_mmu[i] = v & 0x3fff; }
            FLASH_MMU_INDEX => self.flash_mmu_index = v & 0x3ff,
            PSRAM_MMU_CONTENT => { let i = self.psram_mmu_index as usize % MMU_ENTRIES; self.psram_mmu[i] = v & 0x3fff; }
            PSRAM_MMU_INDEX => self.psram_mmu_index = v & 0x3ff,
            _ => {
                self.periph.write32(a, v);
                if self.periph.spi_exec { self.run_spi(); }
                if !self.periph.gpio_s31.g.changes.is_empty() { self.deliver_gpio_output(); }
            }
        }
        self.irq_dirty = true;
    }

    fn deliver_gpio_output(&mut self) {
        let g = &mut self.periph.gpio_s31.g;
        if let Some(ev) = &mut self.gpio_events { for &(pin, level) in &g.changes { ev.push((self.cycles, pin, level)); } }
        self.board.gpio_output_at(self.cycles, &g.changes, g.enable, g.out);
        g.changes.clear();
    }

    /// A flash command through FLASH_SPI1, a PSRAM command through PSRAM_MSPI1.
    fn run_spi(&mut self) {
        self.periph.spi_exec = false;
        let mut none = Vec::new();
        self.periph.flash1.0.execute(&mut self.flash, &mut none);
        self.periph.flash1.0.dirty.clear();
        self.periph.psram1.0.execute(&mut none, &mut self.psram);
        self.periph.psram1.0.dirty.clear();
    }

    /// The flash chip's JEDEC ID (RDID), as the board says which part it carries.
    pub fn set_flash_id(&mut self, id: [u8; 3]) { self.periph.flash0.0.jedec = id; self.periph.flash1.0.jedec = id; }

    pub fn write_flash(&mut self, offset: usize, data: &[u8]) -> Result<(), String> {
        let target = self.flash.get_mut(offset..).and_then(|tail| tail.get_mut(..data.len())).ok_or("flash image too large")?;
        target.copy_from_slice(data);
        Ok(())
    }

    pub fn load_bytes(&mut self, addr: u32, data: &[u8]) -> Result<(), String> {
        for (i, &b) in data.iter().enumerate() {
            let a = addr.wrapping_add(i as u32);
            match self.resolve(a) { Some((m, o, _)) => m[o] = b, None => return Err(format!("load to unmapped {a:#x}")) }
        }
        Ok(())
    }

    pub fn pc_report(&self) -> String {
        let Some(h) = &self.pc_hist else { return String::new() };
        let mut v: Vec<_> = h.iter().collect();
        v.sort_by(|a, b| b.1.cmp(a.1));
        v.iter().take(16).map(|(pc, n)| format!("[emu] pcs {:#010x}: {}", pc, n)).collect::<Vec<_>>().join("\n")
    }

    fn devices(&mut self, cycles: u32) {
        if self.periph.spi_exec { self.run_spi(); }
        self.periph.tick(cycles as u64);
        self.periph.gpio_s31.g.input_changes.clear();
        if !self.periph.gpio_s31.g.changes.is_empty() { self.deliver_gpio_output(); }
    }
}

macro_rules! rd {
    ($self:ident, $addr:expr, $n:expr, $conv:expr) => {{
        let addr = $addr;
        match $self.resolve(addr) {
            Some((b, o, _)) if b.len().saturating_sub(o) >= $n => Ok($conv(&b[o..o + $n])),
            _ => { $self.last_fault = Some((addr, false)); Err(Fault::Unmapped) }
        }
    }};
}

impl Bus for SocBus {
    fn note_code_page(&mut self, _vidx: u32) {}
    fn read8(&mut self, addr: u32) -> Result<u8, Fault> {
        if Self::is_periph(addr) { return Ok(self.periph_read(addr, 1) as u8); }
        rd!(self, addr, 1, |b: &[u8]| b[0])
    }
    fn read16(&mut self, addr: u32) -> Result<u16, Fault> {
        if Self::is_periph(addr) { return Ok(self.periph_read(addr, 2) as u16); }
        rd!(self, addr, 2, |b: &[u8]| u16::from_le_bytes(b.try_into().unwrap()))
    }
    fn read32(&mut self, addr: u32) -> Result<u32, Fault> {
        if Self::is_periph(addr) { return Ok(self.periph_read(addr, 4)); }
        rd!(self, addr, 4, |b: &[u8]| u32::from_le_bytes(b.try_into().unwrap()))
    }
    fn write8(&mut self, addr: u32, v: u8) -> Result<(), Fault> {
        if Self::is_periph(addr) { self.periph_write(addr, v as u32, 1); return Ok(()); }
        match self.resolve(addr) {
            Some((b, o, true)) if o < b.len() => { b[o] = v; Ok(()) }
            _ => { self.last_fault = Some((addr, true)); Err(Fault::Prohibited) }
        }
    }
    fn write16(&mut self, addr: u32, v: u16) -> Result<(), Fault> {
        if Self::is_periph(addr) { self.periph_write(addr, v as u32, 2); return Ok(()); }
        match self.resolve(addr) {
            Some((b, o, true)) if o + 2 <= b.len() => { b[o..o + 2].copy_from_slice(&v.to_le_bytes()); Ok(()) }
            _ => { self.last_fault = Some((addr, true)); Err(Fault::Prohibited) }
        }
    }
    fn write32(&mut self, addr: u32, v: u32) -> Result<(), Fault> {
        if Self::is_periph(addr) { self.periph_write(addr, v, 4); return Ok(()); }
        match self.resolve(addr) {
            Some((b, o, true)) if o + 4 <= b.len() => { b[o..o + 4].copy_from_slice(&v.to_le_bytes()); Ok(()) }
            _ => { self.last_fault = Some((addr, true)); Err(Fault::Prohibited) }
        }
    }
    fn fetch(&mut self, pc: u32) -> Result<[u8; 4], Fault> {
        match self.resolve(pc) {
            Some((b, o, _)) if o < b.len() => {
                let mut r = [0u8; 4];
                for i in 0..4 { if o + i < b.len() { r[i] = b[o + i]; } }
                Ok(r)
            }
            _ => { self.last_fault = Some((pc, false)); Err(Fault::Unmapped) }
        }
    }
    fn tick(&mut self, cycles: u32) -> u32 { self.cycles += cycles as u64; self.devices(cycles); 1 }
    #[inline(always)]
    fn note_pc(&mut self, pc: u32) {
        self.periph.misc.cur_pc = pc;
        if let Some(h) = &mut self.pc_hist { *h.entry(pc & !0x3f).or_default() += 1; }
    }
    #[inline(always)]
    fn note_core(&mut self, core: u32) { self.core = (core & 1) as usize; }
    #[inline(always)]
    fn block_break(&self) -> bool { self.irq_dirty }
}
