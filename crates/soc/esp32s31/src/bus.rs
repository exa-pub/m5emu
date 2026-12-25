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
//!
//! As on the P4, the bus keeps a software TLB and the write versions of its memories
//! (`emu_core::pagemap`), which the RISC-V JIT needs, and delivers device time lazily
//! (`esp_soc::devtime`, see `docs/jit.md`).

use crate::periph::{Peripherals, CLIC_BASE, CLIC_END, CLINT_BASE, CLINT_END, PERIPH_BASE, PERIPH_END};
use emu_core::bus::{FastMem, TlbEntry};
use emu_core::pagemap::PageMap;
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
/// The flash MMU's power-control word after reset: 64 KB pages (code 2), what the ROM and the
/// bootloader of a 64 KB build leave and the direct app entry maps with (**guess**: the register
/// header's reset value 0 would be 256 KB pages; ESP-IDF's bootloader writes the field itself).
pub const FLASH_MMU_CTRL_RESET: u32 = 2 << 3;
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
/// `SPI_MEM_C_MMU_POWER_CTRL_REG` / `SPI_MEM_S_MMU_POWER_CTRL_REG`: the page size in bits 4:3
/// (`mmu_ll_set_page_size`: flash 256, 128, 64, 32 KB for 0-3; PSRAM 64, 32, 16, 8 KB)
const FLASH_MMU_POWER_CTRL: u32 = 0x2050_0384;
const PSRAM_MMU_POWER_CTRL: u32 = 0x2050_2384;
/// The memories, as `PageMap` sources.
const SRC_ROM: u32 = 0; const SRC_SRAM: u32 = 1; const SRC_LP_RAM: u32 = 2; const SRC_FLASH: u32 = 3; const SRC_PSRAM: u32 = 4;

#[derive(emu_snap::Snap)]
pub struct SocBus {
    pub rom: Vec<u8>,
    pub sram: Vec<u8>,
    pub lp_ram: Vec<u8>,
    pub flash: Vec<u8>,
    pub psram: Vec<u8>,
    pub flash_mmu: Vec<u32>,
    /// the MMU power-control words, whose bits 4:3 give each MMU's page size
    pub flash_mmu_ctrl: u32, pub psram_mmu_ctrl: u32,
    pub psram_mmu: Vec<u32>,
    pub flash_mmu_index: u32,
    pub psram_mmu_index: u32,
    pub periph: Peripherals,
    pub board: esp_soc::Board,
    /// the board's chips run in emulated time and drive GPIO edges (an e-paper's BUSY): as on the C6
    board_edges: bool,
    /// the PWM signals the pins carry as the board last heard of them, and the board's speaker on
    /// a pin (`pwm.speaker`), which also hears the levels software drives there
    pub(crate) pwm: esp_soc::board::PwmPins,
    pub(crate) i2s_loop: esp_soc::audio::I2sLoop,
    /// the pads carrying a GP-SPI chip select, as last reported to the board
    reported_cs: u64,
    /// the core whose access this is (`Bus::note_core`): the CLIC is core-local
    pub core: usize,
    pub cycles: u64,
    pub last_fault: Option<(u32, bool)>,
    pub irq_dirty: bool,
    pub gpio_events: Option<Vec<(u64, u8, bool)>>,
    pub debug: esp_soc::DebugFlags,
    pub pc_hist: Option<std::collections::HashMap<u32, u64>>,
    /// the software TLB and write versions of the memories (`emu_core::pagemap`): whatever changes
    /// an MMU or a buffer's size must call `mmu_changed` or `memory_resized`
    pages: PageMap,
    /// device time not delivered yet (`esp_soc::devtime`): delivered at the devices' next
    /// deadline (`device_budget`), at a register access, and at the round after one
    pub dtime: esp_soc::devtime::DeviceTime,
    /// what the cores' cycles take at the CPU clock firmware selected
    pub cpu_clock: esp_soc::cpu_clock::CpuClock,
}

impl esp_periph::sdmmc::DmaMemory for SocBus {
    fn read(&mut self, addr: u32, buf: &mut [u8]) -> bool {
        for (i, b) in buf.iter_mut().enumerate() {
            match self.resolve(addr.wrapping_add(i as u32)) { Some((m, o, _)) => *b = m[o], None => return false }
        }
        true
    }
    fn write(&mut self, addr: u32, data: &[u8]) -> bool {
        for (i, &b) in data.iter().enumerate() {
            match self.resolve(addr.wrapping_add(i as u32)) { Some((m, o, true)) => m[o] = b, _ => { self.written_at(addr, i); return false } }
        }
        self.written_at(addr, data.len());
        true
    }
}

impl SocBus {
    pub fn new(flash_size: usize, psram_size: usize, mac: [u8; 6]) -> Self {
        SocBus {
            rom: vec![0; (ROM_HIGH - ROM_LOW) as usize], sram: vec![0; (SRAM_HIGH - SRAM_LOW) as usize],
            lp_ram: vec![0; (LP_RAM_HIGH - LP_RAM_LOW) as usize],
            flash: vec![0xff; flash_size], psram: vec![0; psram_size],
            flash_mmu: vec![0; MMU_ENTRIES], psram_mmu: vec![0; MMU_ENTRIES], flash_mmu_ctrl: FLASH_MMU_CTRL_RESET, psram_mmu_ctrl: 0, flash_mmu_index: 0, psram_mmu_index: 0,
            periph: Peripherals::new(mac), board: Box::new(esp_soc::NoBoard), board_edges: false, pwm: esp_soc::board::PwmPins::new(crate::periph::S31Gpio::PINS, crate::periph::CPU_HZ), reported_cs: 0, core: 0,
            cycles: 0, last_fault: None, irq_dirty: true, gpio_events: None, debug: Default::default(), pc_hist: None,
            pages: PageMap::new(&[0; 5]), dtime: Default::default(), cpu_clock: esp_soc::cpu_clock::CpuClock::new(crate::periph::CPU_HZ), i2s_loop: Default::default(),
        }.with_pages()
    }

    fn with_pages(mut self) -> Self { self.memory_resized(); self.refresh_cpu_clock(); self }
    /// A buffer was replaced: size the version table again.
    pub fn memory_resized(&mut self) {
        let sizes = [self.rom.len(), self.sram.len(), self.lp_ram.len(), self.flash.len(), self.psram.len()];
        self.pages.resize(&sizes);
    }
    /// An MMU maps its window differently.
    /// log2 of the flash MMU's page size
    #[inline]
    pub fn flash_page_shift(&self) -> u32 { 18 - ((self.flash_mmu_ctrl >> 3) & 3) }
    /// log2 of the PSRAM MMU's page size
    #[inline]
    pub fn psram_page_shift(&self) -> u32 { 16 - ((self.psram_mmu_ctrl >> 3) & 3) }
    pub fn mmu_changed(&mut self) { self.pages.remapped(1 << SRC_FLASH | 1 << SRC_PSRAM); }

    #[inline(always)]
    fn buf(&self, src: u32) -> &[u8] {
        match src { SRC_ROM => &self.rom, SRC_SRAM => &self.sram, SRC_LP_RAM => &self.lp_ram, SRC_FLASH => &self.flash, _ => &self.psram }
    }
    #[inline(always)]
    fn buf_mut(&mut self, src: u32) -> &mut Vec<u8> {
        match src { SRC_ROM => &mut self.rom, SRC_SRAM => &mut self.sram, SRC_LP_RAM => &mut self.lp_ram, SRC_FLASH => &mut self.flash, _ => &mut self.psram }
    }
    /// The mapping of `addr` from the TLB, filled from the memory map (as `resolve` reads it) on a miss.
    #[inline(always)]
    fn lookup(&mut self, addr: u32) -> Option<TlbEntry> {
        match self.pages.get(addr) { Some(e) => Some(e), None => self.tlb_fill(addr) }
    }
    #[inline(never)]
    fn tlb_fill(&mut self, addr: u32) -> Option<TlbEntry> {
        // the uncached windows are the same memory
        let alias = match addr { 0xA000_0000..=0xA3FF_FFFF => FLASH_UNCACHED, 0xC000_0000..=0xC3FF_FFFF => PSRAM_UNCACHED, _ => 0 };
        let a = addr - alias;
        let page = a & !0xffff;
        // a fixed region [lo, hi) of `src` from offset 0, clipped to this 64 KiB page
        let region = |lo: u32, hi: u32, src: u32, w: bool| { let x = page.max(lo); (x, (page + 0x1_0000).min(hi), x - lo, src, w) };
        let mmu = |e: Option<&u32>, shift: u32, valid: u32, mask: u32, src: u32, w: bool, len: usize| {
            let e = *e?;
            if e & valid == 0 { return None; }
            let (size, page) = (1u32 << shift, a & !((1u32 << shift) - 1));
            let off = (e & mask) << shift;
            // a page the memory ends inside is left to `resolve`
            if off as usize + size as usize > len { return None; }
            // the TLB holds at most 64 KiB per entry: the part of a larger page around `a`
            let lo = page.max(a & !0xffff);
            Some((lo, (lo + 0x1_0000).min(page + size), off + (lo - page), src, w))
        };
        let (fs, ps) = (self.flash_page_shift(), self.psram_page_shift());
        let (lo, hi, off, src, w) = match a {
            SRAM_LOW..=0x2F07_FFFF => region(SRAM_LOW, SRAM_HIGH, SRC_SRAM, true),
            FLASH_LOW..=0x43FF_FFFF => mmu(self.flash_mmu.get(((a - FLASH_LOW) >> fs) as usize), fs, FLASH_VALID, 0x7ff, SRC_FLASH, false, self.flash.len())?,
            PSRAM_LOW..=0x53FF_FFFF => mmu(self.psram_mmu.get(((a - PSRAM_LOW) >> ps) as usize), ps, PSRAM_VALID, 0x3ff, SRC_PSRAM, true, self.psram.len())?,
            ROM_LOW..=0x2F84_FFFF => region(ROM_LOW, ROM_HIGH, SRC_ROM, false),
            LP_RAM_LOW..=0x2E00_7FFF => region(LP_RAM_LOW, LP_RAM_HIGH, SRC_LP_RAM, true),
            _ => return None,
        };
        let base = self.buf_mut(src).as_mut_ptr().wrapping_add(off as usize);
        Some(self.pages.insert(lo + alias, hi + alias, base, off, src, w))
    }
    /// Bytes at `addr` changed behind the TLB's back (loaders, DMA, a store that crossed mappings).
    fn written_at(&mut self, addr: u32, len: usize) {
        for a in (0..len as u32).map(|i| addr.wrapping_add(i)) { if let Some(e) = self.lookup(a) { self.pages.bump(&e, a, 1); } }
    }

    /// The SD/MMC host's command and its data, through memory as the IDMAC sees it.
    fn run_sdmmc(&mut self) {
        let mut host = std::mem::take(&mut self.periph.sdmmc);
        host.run(self);
        self.periph.sdmmc = host;
        self.irq_dirty = true;
    }

    pub fn attach_board_devices(&mut self) {
        self.board.set_time_base(crate::periph::CPU_HZ);    // the board counts time in this bus's cycles
        self.board_edges = self.board.uses_gpio_edges();
        self.pwm.speaker.attach(&*self.board);
        self.periph.sdmmc.board_cards = self.board.sd_cards();
        for (bus, address, device) in self.board.i2c_devices() { match bus { 0 => self.periph.i2c.attach(address, device), 1 => self.periph.i2c1.attach(address, device), _ => {} } }
        self.irq_dirty |= { let (up, down) = self.board.board_pulls(); self.periph.gpio_s31.g.set_board_pulls(up, down) | self.periph.gpio_s31.g.set_board_wires(self.board.board_wires()) };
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
                let sh = self.flash_page_shift();
                let e = *self.flash_mmu.get(((addr - FLASH_LOW) >> sh) as usize)?;
                if e & FLASH_VALID == 0 { return None; }
                let off = (((e & 0x7ff) as usize) << sh) | (addr & ((1 << sh) - 1)) as usize;
                (off < self.flash.len()).then_some((&mut self.flash, off, false))
            }
            PSRAM_LOW..=0x53FF_FFFF => {
                let sh = self.psram_page_shift();
                let e = *self.psram_mmu.get(((addr - PSRAM_LOW) >> sh) as usize)?;
                if e & PSRAM_VALID == 0 { return None; }
                let off = (((e & 0x3ff) as usize) << sh) | (addr & ((1 << sh) - 1)) as usize;
                (off < self.psram.len()).then_some((&mut self.psram, off, true))
            }
            ROM_LOW..=0x2F84_FFFF => Some((&mut self.rom, (addr - ROM_LOW) as usize, false)),
            LP_RAM_LOW..=0x2E00_7FFF => Some((&mut self.lp_ram, (addr - LP_RAM_LOW) as usize, true)),
            _ => None,
        }
    }

    #[inline]
    fn is_periph(addr: u32) -> bool {
        (PERIPH_BASE..PERIPH_END).contains(&addr) || (CLIC_BASE..CLIC_END).contains(&addr) || (CLINT_BASE..CLINT_END).contains(&addr) || (CACHE_BASE..CACHE_BASE + 0x1000).contains(&addr) || (DEBUG_BASE..DEBUG_END).contains(&addr)
    }

    /// A register read: the devices see their time first, and their next deadline follows what
    /// the read changed. A write gets the next round instead (as on the P4).
    fn periph_read(&mut self, addr: u32, size: u32) -> u32 {
        self.deliver_devices();
        let v = self.periph_read_now(addr, size);
        let b = self.device_budget();
        self.dtime.set_budget(b);
        v
    }
    fn periph_write(&mut self, addr: u32, v: u32, size: u32) {
        self.deliver_devices();
        self.periph_write_now(addr, v, size);
        self.dtime.touch();
    }

    /// The CPU clock HP_SYS_CLKRST selects (`clk_ll_cpu_get_*` in ESP-IDF's
    /// `esp_hal_clock/esp32s31/include/hal/clk_tree_ll.h`): SOC_CLK_SEL 1:0 (the crystal, the 320 MHz
    /// CPLL, RC_FAST, the PLL's 240 MHz) over CPU_FREQ_CTRL0's divider, 7:0 plus one and the fraction
    /// 10:8 / 13:11.
    fn cpu_hz(&mut self) -> u64 {
        let (src, div) = (self.periph.read32(0x2058_7000) & 3, self.periph.read32(0x2058_7004));
        let src = [40_000_000, 320_000_000, esp_periph::timg::RC_FAST_HZ, 240_000_000][src as usize];
        esp_soc::cpu_clock::divided(src, (div & 0xff) + 1, div >> 8 & 7, div >> 11 & 7)
    }
    /// Follow the CPU clock firmware selected.
    pub(crate) fn refresh_cpu_clock(&mut self) {
        let hz = self.cpu_hz();
        if self.cpu_clock.set_hz(hz) && self.debug.has("clock") {
            eprintln!("[clock] {:.6} s: CPU at {} MHz", self.cycles as f64 / crate::periph::CPU_HZ as f64, hz as f64 / 1e6);
        }
    }

    /// Deliver the device time collected since the last delivery, then derive when the next one is due.
    pub fn flush_devices(&mut self) {
        if !self.deliver_devices() { return; }
        let b = self.device_budget();
        self.dtime.set_budget(b);
    }
    /// `flush_devices` for a caller that derives the next deadline itself, or asks for the next
    /// round: whether any time had been collected.
    fn deliver_devices(&mut self) -> bool {
        let mut c = self.dtime.take();
        if c == 0 { return false; }
        while c > 0 { let k = c.min(u32::MAX as u64); self.devices(k as u32); c -= k; }
        true
    }
    /// The host changed something the devices see: deliver their time first, and the next round.
    pub fn host_edit(&mut self) { self.deliver_devices(); self.dtime.touch(); }

    /// CPU cycles from now until a device could do something without a register access. Early
    /// is fine, late is not; 0 is the next round.
    fn device_budget(&mut self) -> u64 {
        let board = if self.board_edges { self.board.next_deadline() } else { None };
        self.dtime.set_board(board);
        let p = &self.periph;
        if p.pmu.requested() || p.core0_reset || p.spi_exec || !p.gpio_s31.g.changes.is_empty() || !p.gpio_s31.g.input_changes.is_empty() || !p.wifi_mac.mac.tx_pending.is_empty()
            || [&p.spi2, &p.spi3].iter().any(|s| s.dma_tx_pending.is_some() || s.has_pending_transfer())
            // a transmitting RMT channel (its end is not predicted)
            || p.rmt.ch.iter().any(|c| c.running) || !p.rmt.done.is_empty() { return 0; }
        let per_us = crate::periph::CPU_HZ / 1_000_000;
        let now = self.cycles;
        let until_us = |us: u64| (us * per_us).saturating_sub(now);
        let timer = p.cycles_until_timer();
        self.dtime.set_timer(timer);
        let mut b = timer as u64;
        // a transmitter fed by DMA: well before 48 symbols are gone
        if p.rmt.is_running() && p.rmt.dma_room().is_some() { b = b.min(2_000); }
        let mut at = |c: Option<u64>| if let Some(c) = c { b = b.min(c) };
        at(p.wifi_mac.mac.tx_completing.iter().map(|e| until_us(e.0)).min());
        at(p.wifi_mac.mac.air.has_ap().then(|| world::Air::next_event_us(&p.wifi_mac.mac.air).map(until_us)).flatten());
        at(p.usb.cycles_until_sof());
        for i2s in &p.i2s { at(i2s.i2s.cycles_until_tx_frame()); at(i2s.i2s.cycles_until_rx_frame()); }
        at(p.lcd_deadline(0));
        at(board.map(|t| t.saturating_sub(now)));
        b
    }

    fn periph_read_now(&mut self, addr: u32, size: u32) -> u32 {
        let a = addr & !3;
        // GPIO_IN / GPIO_IN1 (0x2058_3064/0x68, `soc/gpio_reg.h`): the board's levels as of now
        if self.board_edges && matches!(a, 0x2058_3064 | 0x2058_3068) { self.irq_dirty |= esp_soc::gpio::deliver_board_inputs(&mut *self.board, &mut self.periph.gpio_s31.g, &mut self.gpio_events, self.cycles); }
        let w = match a {
            CLIC_BASE..=0x1080_1FFF => self.periph.clic[self.core].read(a - CLIC_BASE),
            CLINT_BASE..=0x1001_FFFF => self.periph.clint[self.core ^ (a >> 16 & 1) as usize].read(a & 0xffff),
            CACHE_BASE..=0x2C00_0FFF => self.periph.cache.read(a - CACHE_BASE),
            DEBUG_BASE..=0x2D00_4FFF => self.periph.debug_blocks.read(a - DEBUG_BASE),
            FLASH_MMU_CONTENT => self.flash_mmu[self.flash_mmu_index as usize % MMU_ENTRIES],
            FLASH_MMU_INDEX => self.flash_mmu_index,
            PSRAM_MMU_CONTENT => self.psram_mmu[self.psram_mmu_index as usize % MMU_ENTRIES],
            PSRAM_MMU_INDEX => self.psram_mmu_index,
            FLASH_MMU_POWER_CTRL => self.flash_mmu_ctrl,
            PSRAM_MMU_POWER_CTRL => self.psram_mmu_ctrl,
            _ => self.periph.read32(a),
        };
        esp_periph::mmio::subword_load(w, addr, size)
    }

    fn periph_write_now(&mut self, addr: u32, v: u32, size: u32) {
        let a = addr & !3;
        let old = if size == 4 { 0 } else { self.periph_read_now(a, 4) };
        let v = match size {
            4 => v,
            _ => esp_periph::mmio::subword_store(old, addr, v, size),
        };
        match a {
            CLIC_BASE..=0x1080_1FFF => self.periph.clic[self.core].write(a - CLIC_BASE, v),
            CLINT_BASE..=0x1001_FFFF => self.periph.clint[self.core ^ (a >> 16 & 1) as usize].write(a & 0xffff, v),
            CACHE_BASE..=0x2C00_0FFF => self.periph.cache.write(a - CACHE_BASE, v),
            DEBUG_BASE..=0x2D00_4FFF => self.periph.debug_blocks.write(a - DEBUG_BASE, v),
            FLASH_MMU_CONTENT => { let i = self.flash_mmu_index as usize % MMU_ENTRIES; if self.flash_mmu[i] != v & 0x3fff { self.flash_mmu[i] = v & 0x3fff; self.mmu_changed(); } }
            FLASH_MMU_INDEX => self.flash_mmu_index = v & 0x3ff,
            PSRAM_MMU_CONTENT => { let i = self.psram_mmu_index as usize % MMU_ENTRIES; if self.psram_mmu[i] != v & 0x3fff { self.psram_mmu[i] = v & 0x3fff; self.mmu_changed(); } }
            PSRAM_MMU_INDEX => self.psram_mmu_index = v & 0x3ff,
            FLASH_MMU_POWER_CTRL => { if self.flash_mmu_ctrl != v { self.flash_mmu_ctrl = v; self.mmu_changed(); } }
            PSRAM_MMU_POWER_CTRL => { if self.psram_mmu_ctrl != v { self.psram_mmu_ctrl = v; self.mmu_changed(); } }
            _ => {
                let old_enable = self.periph.gpio_s31.g.enable;
                self.periph.write32(a, v);
                // HP_SYS_CLKRST_SOC_CLK_SEL, HP_SYS_CLKRST_CPU_FREQ_CTRL0: the CPU clock
                if matches!(a, 0x2058_7000 | 0x2058_7004) { self.refresh_cpu_clock(); }
                // LEDC0, LEDC1, the GPIO matrix, HP_SYS_CLKRST (their clocks): what the pins' PWM signals are
                if matches!(a >> 12, 0x20392 | 0x2039C | 0x20583 | 0x20587) { self.deliver_pwm(); }
                if self.periph.spi_exec { self.run_spi(); }
                if self.periph.sdmmc.pending() { self.run_sdmmc(); }
                // a register list software started runs at once
                if a >> 12 == 0x20341 {
                    if let Some((entry, to_mem, head)) = self.periph.pau.take_start(self.periph.lp.rams[0].read(0x15c)) { let l = self.periph.pau.layout(); esp_periph::regdma::run(self, l, entry, to_mem, head); }
                }
                // a memory-to-memory channel copies as its second half starts
                if a >> 12 == 0x20343 && self.periph.ahb_dma.dma.inner.gdma.m2m_pending() { let mut g = std::mem::take(&mut self.periph.ahb_dma.dma.inner.gdma); g.m2m_step(self); self.periph.ahb_dma.dma.inner.gdma = g; }
                if a >> 12 == 0x20348 && self.periph.axi_dma.dma.inner.gdma.m2m_pending() { let mut g = std::mem::take(&mut self.periph.axi_dma.dma.inner.gdma); g.m2m_step(self); self.periph.axi_dma.dma.inner.gdma = g; }
                // a matrix write may route a pad to a chip select or away from one
                // a pad that starts or stops being driven low changes no level, but the board sees it
                if !self.periph.gpio_s31.g.changes.is_empty() || old_enable != self.periph.gpio_s31.g.enable || ((0x2058_3000..0x2058_4000).contains(&a) && self.spi_cs_pads() != self.reported_cs) {
                    self.deliver_gpio_output();
                }
                if self.periph.sha.dma_pending { self.sha_dma_step(); }
                if self.periph.aes.dma_pending { self.aes_dma_step(); }
                self.gpspi_step();
            }
        }
        self.irq_dirty = true;
    }

    /// The pads the GPIO matrix routes a GP-SPI chip select to (`include/soc/gpio_sig_map.h`: SPI2
    /// CS0..CS5 62..67, SPI3 CS0..CS2 52, 46, 45): they carry the controller's select, high
    /// (inactive) between its transactions, not GPIO_OUT.
    fn spi_cs_pads(&self) -> u64 {
        let g = &self.periph.gpio_s31.g;
        g.func_out_sel.iter().take(crate::periph::S31Gpio::PINS as usize).enumerate()
            .fold(0u64, |m, (pin, &sel)| if matches!(sel & 0x1ff, 45 | 46 | 52 | 62..=67) { m | 1 << pin } else { m }) & g.enable
    }

    /// Tell the board which pins carry which PWM signal, where that changed.
    pub(crate) fn deliver_pwm(&mut self) {
        let p = &self.periph;
        self.pwm.deliver(self.cycles, &mut *self.board, |pin| p.pwm_output(pin));
    }

    fn deliver_gpio_output(&mut self) {
        let cs = self.spi_cs_pads();
        let g = &mut self.periph.gpio_s31.g;
        let out = g.out | cs;
        for c in &mut g.changes { c.1 = out & (1u64 << c.0) != 0; }
        // a pad that became a chip select (or stopped being one) changes level as well
        let mut moved = (cs ^ self.reported_cs) & g.enable & !g.changes.iter().fold(0u64, |m, c| m | 1 << c.0);
        while moved != 0 { let pin = moved.trailing_zeros() as u8; g.changes.push((pin, out & (1u64 << pin) != 0)); moved &= moved - 1; }
        self.reported_cs = cs;
        if let Some(ev) = &mut self.gpio_events { for &(pin, level) in &g.changes { ev.push((self.cycles, pin, level)); } }
        self.pwm.speaker.gpio(self.cycles, &g.changes);
        self.board.gpio_output_at(self.cycles, &g.changes, g.enable, out);
        g.changes.clear();
    }

    /// A flash command through FLASH_SPI1, a PSRAM command through PSRAM_MSPI1.
    fn run_spi(&mut self) {
        self.periph.spi_exec = false;
        let mut none = Vec::new();
        self.periph.flash1.0.execute(&mut self.flash, &mut none);
        self.periph.psram1.0.execute(&mut none, &mut self.psram);
        use esp_periph::spi_mem::DirtyMem;
        let dirty: Vec<_> = std::mem::take(&mut self.periph.flash1.0.dirty).into_iter().chain(std::mem::take(&mut self.periph.psram1.0.dirty)).collect();
        for (mem, off, len) in dirty { self.pages.written(if mem == DirtyMem::Flash { SRC_FLASH } else { SRC_PSRAM }, off, len); }
    }

    /// The flash chip's JEDEC ID (RDID), as the board says which part it carries.
    pub fn set_flash_id(&mut self, id: [u8; 3]) { self.periph.flash0.0.jedec = id; self.periph.flash1.0.jedec = id; }

    /// The eFuse user-data block (`BLOCK_USR_DATA`, `EFUSE_RD_USR_DATA0_REG` 0x88 on, eight words)
    /// as the board's maker programmed it.
    pub fn set_efuse_user_data(&mut self, bytes: &[u8]) {
        for (i, w) in bytes.chunks(4).take(8).enumerate() {
            let mut b = [0u8; 4];
            b[..w.len()].copy_from_slice(w);
            esp_periph::Device::write(&mut self.periph.efuse, 0x88 + 4 * i as u32, u32::from_le_bytes(b));
        }
    }

    pub fn write_flash(&mut self, offset: usize, data: &[u8]) -> Result<(), String> {
        let target = self.flash.get_mut(offset..).and_then(|tail| tail.get_mut(..data.len())).ok_or("flash image too large")?;
        target.copy_from_slice(data);
        self.pages.written(SRC_FLASH, offset, data.len());
        Ok(())
    }

    pub fn load_bytes(&mut self, addr: u32, data: &[u8]) -> Result<(), String> {
        for (i, &b) in data.iter().enumerate() {
            let a = addr.wrapping_add(i as u32);
            match self.resolve(a) { Some((m, o, _)) => m[o] = b, None => return Err(format!("load to unmapped {a:#x}")) }
        }
        self.written_at(addr, data.len());
        Ok(())
    }

    pub fn pc_report(&self) -> String {
        let Some(h) = &self.pc_hist else { return String::new() };
        let mut v: Vec<_> = h.iter().collect();
        v.sort_by(|a, b| b.1.cmp(a.1));
        v.iter().take(16).map(|(pc, n)| format!("[emu] pcs {:#010x}: {}", pc, n)).collect::<Vec<_>>().join("\n")
    }

    /// The RMT's channels with DMA (AHB DMA): symbols into the
    /// transmitter's memory as it has room, received ones out, the end of a reception as the list's end.
    fn rmt_dma_step(&mut self) {
        const RMT: u32 = crate::periph::S31AhbDma::RMT;
        if let (Some(room), Some(ch)) = (self.periph.rmt.dma_room(), self.periph.ahb_dma.dma.inner.gdma.out_channel_for(RMT)) {
            let mut c = self.periph.ahb_dma.dma.inner.gdma.out[ch];
            let before = c.int_raw;
            let bytes = c.pull(self, room * 4, false);
            self.periph.ahb_dma.dma.inner.gdma.out[ch] = c;
            self.irq_dirty |= c.int_raw != before;
            self.periph.rmt.dma_symbols(bytes.chunks_exact(4).map(|w| u32::from_le_bytes(w.try_into().unwrap())));
        }
        if let Some((words, end)) = self.periph.rmt.dma_received() {
            if let Some(ch) = self.periph.ahb_dma.dma.inner.gdma.in_channel_for(RMT) {
                let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
                let mut c = self.periph.ahb_dma.dma.inner.gdma.inp[ch];
                c.push(self, &bytes, 0, end);
                self.periph.ahb_dma.dma.inner.gdma.inp[ch] = c;
                self.irq_dirty = true;
            }
        }
    }

    fn devices(&mut self, cycles: u32) {
        if self.periph.spi_exec { self.run_spi(); }
        self.i2s_step(cycles as u64);
        self.lcd_step(cycles as u64);
        self.wifi_step();
        self.periph.tick(cycles as u64);
        self.rmt_dma_step();
        // a duty written earlier takes effect at the timer's overflow, a fade's steps at theirs
        let p = &self.periph;
        self.pwm.deliver_if_latched(p.ledc[0].latched + p.ledc[1].latched, self.cycles, &mut *self.board, |pin| p.pwm_output(pin));
        if !self.periph.gpio_s31.g.changes.is_empty() { self.deliver_gpio_output(); }
        self.gpspi_step();
        // what the RMT sent, to the pad its channel's signal is routed to (`RMT_SIG_OUT0_IDX` 246 + n)
        if !self.periph.rmt.done.is_empty() {
            for (ch, bits) in std::mem::take(&mut self.periph.rmt.done) {
                let sel = 246 + ch as u32;
                let pin = self.periph.gpio_s31.g.func_out_sel.iter().take(crate::periph::S31Gpio::PINS as usize).position(|&s| s & 0x1ff == sel).map_or(u8::MAX, |p| p as u8);
                self.board.rmt_frame(pin, &bits);
            }
            self.irq_dirty = true;
        }
        if self.board_edges { self.irq_dirty |= esp_soc::gpio::deliver_board_inputs(&mut *self.board, &mut self.periph.gpio_s31.g, &mut self.gpio_events, self.cycles); }
    }

    /// GP-SPI2 and GP-SPI3: their data phases through the AXI DMA, then their transfers to the
    /// board, after the GPIO edges that preceded them (a display's D/C line is a GPIO set right
    /// before each transaction).
    fn gpspi_step(&mut self) {
        for host in [2u8, 3] {
            if self.gpspi(host).dma_tx_pending.is_some() { self.gpspi_dma_tx(host); }
            if !self.gpspi(host).has_pending_transfer() { continue; }
            if !self.periph.gpio_s31.g.changes.is_empty() { self.deliver_gpio_output(); }
            let Some(transfer) = self.gpspi(host).take_transfer() else { continue };
            let rx = if self.board.uses_spi_pins() {
                let pins = self.gpspi_pins(host);
                let (pre, data) = transfer.tx.split_at(transfer.pre_len.min(transfer.tx.len()));
                let tx_bits = if transfer.mosi { transfer.data_bits.min(data.len() * 8) } else { 0 };
                self.board.spi_exchange(&esp_soc::board::SpiTransfer { host, pins, pre, pre_bits: pre.len() * 8, dummy_bits: transfer.dummy_bits,
                                                                    tx: data, tx_bits, rx_bits: transfer.rx_len * 8, full_duplex: transfer.full_duplex, cs_keep: transfer.cs_keep })
            } else {
                self.board.spi_transfer(host, &transfer.tx, transfer.rx_len)
            };
            // in full duplex the host hears its own MOSI when the matrix takes MISO from that pad
            let looped = transfer.full_duplex && transfer.mosi && transfer.rx_len > 0 && self.periph.gpio_s31.g.loops(if host == 2 { 54 } else { 48 }, if host == 2 { 55 } else { 49 });
            let rx = if looped { transfer.tx[transfer.pre_len.min(transfer.tx.len())..].to_vec() } else { rx };
            // DMA_RX_ENA: the received bytes go into the AXI DMA's list
            if transfer.dma_rx && transfer.rx_len > 0 {
                let mut g = std::mem::take(&mut self.periph.axi_dma.dma.inner.gdma);
                g.receive(host as u32 - 1, &rx, transfer.rx_len, self);
                self.periph.axi_dma.dma.inner.gdma = g;
            }
            self.gpspi(host).finish_transfer(transfer, &rx);
        }
    }

    fn gpspi(&mut self, host: u8) -> &mut esp_periph::GpSpi { if host == 2 { &mut self.periph.spi2 } else { &mut self.periph.spi3 } }

    /// AES through its DMA channels (`esp_periph::Gdma::aes_step`; the AXI DMA's
    /// peripherals 4 and 5, `hal/gdma_channel.h`), in the round that has both started.
    fn aes_dma_step(&mut self) {
        let (mut g, mut aes) = (std::mem::take(&mut self.periph.axi_dma.dma.inner.gdma), std::mem::take(&mut self.periph.aes));
        self.irq_dirty |= g.aes_step(4, &mut aes, self);
        self.periph.axi_dma.dma.inner.gdma = g;
        self.periph.aes = aes;
    }
    /// The same for the SHA accelerator (`esp_periph::Gdma::sha_step`).
    fn sha_dma_step(&mut self) {
        let (mut g, mut sha) = (std::mem::take(&mut self.periph.axi_dma.dma.inner.gdma), std::mem::take(&mut self.periph.sha));
        self.irq_dirty |= g.sha_step(5, &mut sha, self);
        self.periph.axi_dma.dma.inner.gdma = g;
        self.periph.sha = sha;
    }
    /// A GP-SPI's MOSI data through the AXI DMA out-channel bound to it (`SOC_GDMA_TRIG_PERIPH_SPI2`
    /// = 1, `_SPI3` = 2, `hal/gdma_channel.h`): walk the descriptor chain, hand the bytes to the
    /// SPI model, complete the channel (OUT_DONE, OUT_EOF, OUT_TOTAL_EOF).
    fn gpspi_dma_tx(&mut self, host: u8) {
        let Some(bits) = self.gpspi(host).dma_tx_pending else { return };
        let want = (bits as usize).div_ceil(8);
        let peri = if host == 2 { 1 } else { 2 };
        let Some(ch) = self.periph.axi_dma.dma.inner.gdma.out_channel_for(peri) else { return };   // not started yet: the next round retries
        let mut c = self.periph.axi_dma.dma.inner.gdma.out[ch];
        let data = c.pull(self, want, false);
        self.periph.axi_dma.dma.inner.gdma.out[ch] = c;
        self.gpspi(host).complete_dma_tx(&data);
    }

    /// The pads a GP-SPI drives, from the GPIO matrix (`GPIO_FUNCn_OUT_SEL_CFG`):
    /// its clock, its MOSI while the transfer has one, and the chip selects it drives
    /// (CS0 unless `SPI_MISC` disables it) or that are GPIOs driven low. Signals
    /// (`soc/gpio_sig_map.h`): SPI2 CLK 53, D 55, CS0 62; SPI3 CLK 47, D 49, CS0 52; GPIO 256.
    fn gpspi_pins(&mut self, host: u8) -> esp_soc::board::SpiPins {
        let (clk, d, cs0) = if host == 2 { (53, 55, 62) } else { (47, 49, 52) };
        let (user, misc) = { let s = self.gpspi(host); (s.read(0x10), s.read(0x20)) };
        let g = &mut self.periph.gpio_s31.g;
        let mut pins = esp_soc::board::SpiPins::default();
        // all 62 pads (`periph::S31Gpio::PINS`)
        for n in 0..crate::periph::S31Gpio::PINS as u32 {
            let sel = g.func_out_sel[n as usize] & 0x1ff;
            let bit = 1u64 << n;
            if sel == clk { pins.sclk |= bit; }
            if sel == d && user & (1 << 31 | 1 << 30 | 1 << 27) != 0 { pins.mosi |= bit; }
            if sel == cs0 && misc & (1 | 1 << 7) == 0 { pins.cs |= bit; }
            if sel == 256 && g.enable & bit != 0 && g.out & bit == 0 { pins.cs |= bit; }
        }
        pins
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

/// A load through the TLB, when the access lies in one mapping.
macro_rules! fast_rd {
    ($self:ident, $addr:expr, $n:expr, $t:ty) => {
        if let Some(e) = $self.lookup($addr) {
            if e.hi - $addr >= $n {
                let o = (e.off + ($addr - e.lo)) as usize;
                return Ok(<$t>::from_le_bytes($self.buf(e.src)[o..o + $n].try_into().unwrap()));
            }
        }
    };
}
/// A store through the TLB, when the access lies in one writable mapping.
macro_rules! fast_wr {
    ($self:ident, $addr:expr, $v:expr, $n:expr) => {
        if let Some(e) = $self.lookup($addr) {
            if e.writable != 0 && e.hi - $addr >= $n {
                let o = (e.off + ($addr - e.lo)) as usize;
                $self.buf_mut(e.src)[o..o + $n].copy_from_slice(&$v.to_le_bytes());
                $self.pages.bump(&e, $addr, $n);
                return Ok(());
            }
        }
    };
}

impl Bus for SocBus {
    fn note_code_page(&mut self, _vidx: u32) {}   // every store moves the versions of what it writes
    fn read8(&mut self, addr: u32) -> Result<u8, Fault> {
        fast_rd!(self, addr, 1, u8);
        if Self::is_periph(addr) { return Ok(self.periph_read(addr, 1) as u8); }
        rd!(self, addr, 1, |b: &[u8]| b[0])
    }
    fn read16(&mut self, addr: u32) -> Result<u16, Fault> {
        fast_rd!(self, addr, 2, u16);
        if Self::is_periph(addr) { return Ok(self.periph_read(addr, 2) as u16); }
        rd!(self, addr, 2, |b: &[u8]| u16::from_le_bytes(b.try_into().unwrap()))
    }
    fn read32(&mut self, addr: u32) -> Result<u32, Fault> {
        fast_rd!(self, addr, 4, u32);
        if Self::is_periph(addr) { return Ok(self.periph_read(addr, 4)); }
        rd!(self, addr, 4, |b: &[u8]| u32::from_le_bytes(b.try_into().unwrap()))
    }
    fn write8(&mut self, addr: u32, v: u8) -> Result<(), Fault> {
        fast_wr!(self, addr, v, 1);
        if Self::is_periph(addr) { self.periph_write(addr, v as u32, 1); return Ok(()); }
        match self.resolve(addr) {
            Some((b, o, true)) if o < b.len() => { b[o] = v; self.written_at(addr, 1); Ok(()) }
            _ => { self.last_fault = Some((addr, true)); Err(Fault::Prohibited) }
        }
    }
    fn write16(&mut self, addr: u32, v: u16) -> Result<(), Fault> {
        fast_wr!(self, addr, v, 2);
        if Self::is_periph(addr) { self.periph_write(addr, v as u32, 2); return Ok(()); }
        match self.resolve(addr) {
            Some((b, o, true)) if o + 2 <= b.len() => { b[o..o + 2].copy_from_slice(&v.to_le_bytes()); self.written_at(addr, 2); Ok(()) }
            _ => { self.last_fault = Some((addr, true)); Err(Fault::Prohibited) }
        }
    }
    fn write32(&mut self, addr: u32, v: u32) -> Result<(), Fault> {
        fast_wr!(self, addr, v, 4);
        if Self::is_periph(addr) { self.periph_write(addr, v, 4); return Ok(()); }
        match self.resolve(addr) {
            Some((b, o, true)) if o + 4 <= b.len() => { b[o..o + 4].copy_from_slice(&v.to_le_bytes()); self.written_at(addr, 4); Ok(()) }
            _ => { self.last_fault = Some((addr, true)); Err(Fault::Prohibited) }
        }
    }
    fn fetch(&mut self, pc: u32) -> Result<[u8; 4], Fault> {
        if let Some(e) = self.lookup(pc) {
            if e.hi - pc >= 4 { let o = (e.off + (pc - e.lo)) as usize; return Ok(self.buf(e.src)[o..o + 4].try_into().unwrap()); }
        }
        match self.resolve(pc) {
            Some((b, o, _)) if o < b.len() => {
                let mut r = [0u8; 4];
                for i in 0..4 { if o + i < b.len() { r[i] = b[o + i]; } }
                Ok(r)
            }
            _ => { self.last_fault = Some((pc, false)); Err(Fault::Unmapped) }
        }
    }
    #[inline(always)]
    fn page_versions(&self) -> &[u32] { self.pages.versions() }
    fn code_page(&mut self, pc: u32) -> u32 { match self.lookup(pc) { Some(e) => PageMap::page_of(&e, pc), None => self.pages.unmapped() } }
    fn fast_mem(&mut self) -> Option<FastMem> { Some(self.pages.fast_mem()) }
    fn tlb_entry(&mut self, addr: u32) -> Option<TlbEntry> { self.lookup(addr) }
    #[inline(always)]
    fn chain_allowed(&self) -> bool { !self.irq_dirty && !esp_soc::SocBus::sw_reset(self) }
    fn tick(&mut self, cycles: u32) -> u32 {
        let time = self.cpu_clock.time_of(cycles);
        self.cycles += time;
        if !self.dtime.tick(time) { return 0; }
        self.flush_devices();
        1
    }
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
