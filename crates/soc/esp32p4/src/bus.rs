//! ESP32-P4 memory map (`include/soc/soc.h`, `include/soc/ext_mem_defs.h`).
//!
//! Mask ROM at 0x4FC0_0000 (128 KB), L2MEM at 0x4FF0_0000 (768 KB), TCM at 0x3010_0000 (8 KB),
//! LP ROM at 0x5010_0000 and LP RAM at 0x5010_8000, flash at 0x4000_0000 and PSRAM at 0x4800_0000
//! through two 1024-entry MMUs of 64 KB pages, programmed through the item registers of their
//! MSPI0 (`SPI_MEM_C_MMU_ITEM_*` at 0x5008_C37C, `SPI_MEM_S_MMU_ITEM_*` at 0x5008_E37C). A flash
//! entry is valid with bit 12 and holds its page in bits 10:0, a PSRAM entry bit 11 and 9:0
//! (`SOC_MMU_FLASH_VALID`, `SOC_MMU_PSRAM_VALID`). L2MEM and PSRAM are also seen uncached
//! 0x4000_0000 higher (`SOC_NON_CACHEABLE_OFFSET_*`), which is the same memory here.
//! The ROM keeps its stack and data at the top of L2MEM. HP peripherals sit at
//! 0x5000_0000..0x5010_0000, LP peripherals at 0x5011_0000..0x5013_0000, the CPU's own blocks
//! (cache controller, trace, bus monitor) at 0x3FF0_0000.
//!
//! The board's parts catch up with device time when one of them is due, at least every 100 µs
//! (`BOARD_STEP`) and at every read of GPIO_IN, and the next deadline of theirs bounds device
//! time. A Wi-Fi co-processor on the SD host (`esp_soc::coproc`) runs in turns with this machine.

use crate::periph::{Peripherals, CLIC_BASE, CLIC_END, CLINT_BASE, CLINT_END, PERIPH_BASE, PERIPH_END, TCP_BASE, TCP_END};
use emu_core::bus::{FastMem, TlbEntry};
use emu_core::pagemap::PageMap;
use riscv_rv32::bus::{Bus, Fault};

/// GPIO matrix output signal of RMT TX channel 0 (`RMT_SIG_PAD_OUT0_IDX`, soc/gpio_sig_map.h); channel n is this + n.
pub const RMT_SIG_OUT0: u32 = 246;
pub const ROM_LOW: u32 = 0x4FC0_0000;
pub const ROM_HIGH: u32 = 0x4FC2_0000;
pub const L2MEM_LOW: u32 = 0x4FF0_0000;
pub const L2MEM_HIGH: u32 = 0x4FFC_0000;
pub const TCM_LOW: u32 = 0x3010_0000;
pub const TCM_HIGH: u32 = 0x3010_2000;
pub const LP_ROM_LOW: u32 = 0x5010_0000;
pub const LP_RAM_LOW: u32 = 0x5010_8000;
pub const LP_RAM_HIGH: u32 = 0x5011_0000;
pub const FLASH_LOW: u32 = 0x4000_0000;
pub const FLASH_HIGH: u32 = 0x4400_0000;
pub const PSRAM_LOW: u32 = 0x4800_0000;
pub const PSRAM_HIGH: u32 = 0x4C00_0000;
pub const MMU_ENTRIES: usize = 1024;
pub const FLASH_VALID: u32 = 1 << 12;
pub const PSRAM_VALID: u32 = 1 << 11;
pub const UNCACHED: u32 = 0x4000_0000;
/// The memories, as `PageMap` sources.
const SRC_ROM: u32 = 0; const SRC_L2MEM: u32 = 1; const SRC_TCM: u32 = 2; const SRC_LP_ROM: u32 = 3; const SRC_LP_RAM: u32 = 4;
const SRC_FLASH: u32 = 5; const SRC_PSRAM: u32 = 6;

#[derive(emu_snap::Snap)]
pub struct SocBus {
    pub rom: Vec<u8>,
    pub l2mem: Vec<u8>,
    pub tcm: Vec<u8>,
    pub lp_rom: Vec<u8>,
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
    /// A source may have changed since the lines were last derived (by a read or device time).
    pub lines_stale: bool,
    pub gpio_events: Option<Vec<(u64, u8, bool)>>,
    pub debug: esp_soc::DebugFlags,
    pub pc_hist: Option<std::collections::HashMap<u32, u64>>,
    /// the chip revision the eFuses report (major, minor)
    pub rev: (u32, u32),
    /// a co-processor on the board (`attach_coprocessor`), its enable pin, and when it next runs
    pub coproc: Option<(Box<dyn esp_soc::coproc::Coprocessor>, u8)>,
    coproc_next_ns: u64,
    /// the level of its enable last seen
    coproc_enable: bool,
    /// the board's chips run in emulated time (`BoardModel::uses_gpio_edges`)
    board_edges: bool,
    /// the PWM signals the pins carry as the board last heard of them, and the board's speaker on
    /// a pin (`pwm.speaker`), which also hears the levels software drives there
    pub(crate) pwm: esp_soc::board::PwmPins,
    pub(crate) i2s_loop: esp_soc::audio::I2sLoop,
    /// when the board's parts last caught up
    board_at: u64,
    /// the software TLB and write versions of the memories (`emu_core::pagemap`): whatever changes
    /// an MMU or a buffer's size must call `mmu_changed` or `memory_resized`
    pages: PageMap,
    /// device time not delivered yet (`esp_soc::devtime`): delivered at the devices' next
    /// deadline (`device_budget`), at a register access, and at the round after one
    pub dtime: esp_soc::devtime::DeviceTime,
    /// what the cores' cycles take at the CPU clock firmware selected
    pub cpu_clock: esp_soc::cpu_clock::CpuClock,
}

/// GP-SPI2's GPIO-matrix signals (`soc/gpio_sig_map.h`): CLK 53, Q (MISO, input) 54, D (MOSI) 55,
/// CS0 62; a pad that is a plain GPIO selects signal 256.
const SPI2_CLK: u32 = 53; const SPI2_Q: u32 = 54; const SPI2_D: u32 = 55; const SPI2_CS0: u32 = 62; const SIG_GPIO_OUT: u32 = 256;
/// The AXI DMA's peripheral number of GP-SPI2 (`AXI_DMA_OUT_PERI_SEL_CHn` = 1, as ESP-IDF selects it).
const AXI_DMA_SPI2: u32 = 1;
/// The AXI DMA's peripheral numbers of the AES and SHA accelerators (`SOC_GDMA_TRIG_PERIPH_AES0`
/// = 4, `_SHA0` = 5, both on the AXI bus: `soc/esp32p4/include/soc/gdma_channel.h`).
const AXI_DMA_AES: u32 = 4;
const AXI_DMA_SHA: u32 = 5;
/// The P4's pads (GPIO 0..56).
const PADS: u8 = 57;

/// How far the co-processor runs ahead in one turn: its answers on the SDIO bus come at most this
/// late (a guess at a grain fine enough for ESP-Hosted's timeouts and coarse enough to run fast).
const COPROC_SLICE_NS: u64 = 100_000;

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

/// The longest the board's parts wait for device time on the P4: 100 µs.
const BOARD_STEP: u64 = crate::periph::CPU_HZ / 10_000;

impl SocBus {
    pub fn new(flash_size: usize, psram_size: usize, mac: [u8; 6], rev: (u32, u32)) -> Self {
        SocBus {
            rom: vec![0; (ROM_HIGH - ROM_LOW) as usize], l2mem: vec![0; (L2MEM_HIGH - L2MEM_LOW) as usize],
            tcm: vec![0; (TCM_HIGH - TCM_LOW) as usize], lp_rom: vec![0; 0x4000], lp_ram: vec![0; (LP_RAM_HIGH - LP_RAM_LOW) as usize],
            flash: vec![0xff; flash_size], psram: vec![0; psram_size],
            flash_mmu: vec![0; MMU_ENTRIES], psram_mmu: vec![0; MMU_ENTRIES], flash_mmu_index: 0, psram_mmu_index: 0,
            periph: Peripherals::new(mac, rev), board: Box::new(esp_soc::NoBoard), core: 0,
            cycles: 0, last_fault: None, irq_dirty: true, lines_stale: true, gpio_events: None, debug: Default::default(), pc_hist: None, rev, coproc: None, coproc_next_ns: 0, coproc_enable: true, board_edges: false, pwm: esp_soc::board::PwmPins::new(crate::periph::P4Gpio::PINS, crate::periph::CPU_HZ), board_at: 0,
            pages: PageMap::new(&[0; 7]), dtime: Default::default(), cpu_clock: esp_soc::cpu_clock::CpuClock::new(crate::periph::CPU_HZ), i2s_loop: Default::default(),
        }.with_pages()
    }

    fn with_pages(mut self) -> Self { self.memory_resized(); self.refresh_cpu_clock(); self }
    /// A buffer was replaced: size the version table again.
    pub fn memory_resized(&mut self) {
        let sizes = [self.rom.len(), self.l2mem.len(), self.tcm.len(), self.lp_rom.len(), self.lp_ram.len(), self.flash.len(), self.psram.len()];
        self.pages.resize(&sizes);
    }
    /// An MMU maps its window differently.
    pub fn mmu_changed(&mut self) { self.pages.remapped(1 << SRC_FLASH | 1 << SRC_PSRAM); }

    #[inline(always)]
    fn buf(&self, src: u32) -> &[u8] {
        match src { SRC_ROM => &self.rom, SRC_L2MEM => &self.l2mem, SRC_TCM => &self.tcm, SRC_LP_ROM => &self.lp_rom, SRC_LP_RAM => &self.lp_ram, SRC_FLASH => &self.flash, _ => &self.psram }
    }
    #[inline(always)]
    fn buf_mut(&mut self, src: u32) -> &mut Vec<u8> {
        match src { SRC_ROM => &mut self.rom, SRC_L2MEM => &mut self.l2mem, SRC_TCM => &mut self.tcm, SRC_LP_ROM => &mut self.lp_rom, SRC_LP_RAM => &mut self.lp_ram, SRC_FLASH => &mut self.flash, _ => &mut self.psram }
    }
    /// The mapping of `addr` from the TLB, filled from the memory map (as `resolve` reads it) on a miss.
    #[inline(always)]
    fn lookup(&mut self, addr: u32) -> Option<TlbEntry> {
        match self.pages.get(addr) { Some(e) => Some(e), None => self.tlb_fill(addr) }
    }
    #[inline(never)]
    fn tlb_fill(&mut self, addr: u32) -> Option<TlbEntry> {
        // the uncached windows are the same memory
        let alias = if (0x8FF0_0000..0x8FFC_0000).contains(&addr) || (0x8800_0000..0x8C00_0000).contains(&addr) { UNCACHED } else { 0 };
        let a = addr - alias;
        let page = a & !0xffff;
        // a fixed region [lo, hi) of `src` from offset 0, clipped to this 64 KiB page
        let region = |lo: u32, hi: u32, src: u32, w: bool| { let x = page.max(lo); (x, (page + 0x1_0000).min(hi), x - lo, src, w) };
        let mmu = |e: u32, valid: u32, mask: u32, src: u32, w: bool, len: usize| {
            if e & valid == 0 { return None; }
            let off = (e & mask) << 16;
            // a page the memory ends inside is left to `resolve`
            (off as usize + 0x1_0000 <= len).then_some((page, page + 0x1_0000, off, src, w))
        };
        let (lo, hi, off, src, w) = match a {
            L2MEM_LOW..=0x4FFB_FFFF => region(L2MEM_LOW, L2MEM_HIGH, SRC_L2MEM, true),
            FLASH_LOW..=0x43FF_FFFF => mmu(self.flash_mmu[((a - FLASH_LOW) >> 16) as usize], FLASH_VALID, 0x7ff, SRC_FLASH, false, self.flash.len())?,
            PSRAM_LOW..=0x4BFF_FFFF => mmu(self.psram_mmu[((a - PSRAM_LOW) >> 16) as usize], PSRAM_VALID, 0x3ff, SRC_PSRAM, true, self.psram.len())?,
            ROM_LOW..=0x4FC1_FFFF => region(ROM_LOW, ROM_HIGH, SRC_ROM, false),
            TCM_LOW..=0x3010_1FFF => region(TCM_LOW, TCM_HIGH, SRC_TCM, true),
            LP_ROM_LOW..=0x5010_3FFF => region(LP_ROM_LOW, LP_ROM_LOW + 0x4000, SRC_LP_ROM, false),
            LP_RAM_LOW..=0x5010_FFFF => region(LP_RAM_LOW, LP_RAM_HIGH, SRC_LP_RAM, true),
            _ => return None,
        };
        let base = self.buf_mut(src).as_mut_ptr().wrapping_add(off as usize);
        Some(self.pages.insert(lo + alias, hi + alias, base, off, src, w))
    }
    /// Bytes at `addr` changed behind the TLB's back (loaders, DMA, a store that crossed mappings).
    fn written_at(&mut self, addr: u32, len: usize) {
        for a in (0..len as u32).map(|i| addr.wrapping_add(i)) { if let Some(e) = self.lookup(a) { self.pages.bump(&e, a, 1); } }
    }

    pub fn attach_board_devices(&mut self) {
        self.board.set_time_base(crate::periph::CPU_HZ);    // the board counts time in this bus's cycles
        self.board_edges = self.board.uses_gpio_edges();
        self.pwm.speaker.attach(&*self.board);
        self.periph.sdmmc.board_cards = self.board.sd_cards();
        for (bus, address, device) in self.board.i2c_devices() { match bus { 0 => self.periph.i2c.attach(address, device), 1 => self.periph.i2c1.attach(address, device), _ => {} } }
        // the LP I2C controller reaches the same chips, where its pads are theirs: a third
        // endpoint of each (every chip has its pins, so a controller reaches only its own bus)
        for (bus, address, device) in self.board.i2c_devices() { if bus == 0 { self.periph.lp_i2c.attach(address, device); } }
        self.irq_dirty |= { let (up, down) = self.board.board_pulls(); self.periph.gpio.set_board_pulls(up, down) | self.periph.gpio.set_board_wires(self.board.board_wires()) };
        for (pin, level) in self.board.input_levels() { self.irq_dirty |= self.periph.gpio.set_input(pin, level); }
    }

    /// Where a byte lives: (buffer, offset, writable).
    fn resolve(&mut self, addr: u32) -> Option<(&mut Vec<u8>, usize, bool)> {
        let addr = if (0x8FF0_0000..0x8FFC_0000).contains(&addr) || (0x8800_0000..0x8C00_0000).contains(&addr) { addr - UNCACHED } else { addr };
        match addr {
            L2MEM_LOW..=0x4FFB_FFFF => Some((&mut self.l2mem, (addr - L2MEM_LOW) as usize, true)),
            FLASH_LOW..=0x43FF_FFFF => {
                let e = self.flash_mmu[((addr - FLASH_LOW) >> 16) as usize];
                if e & FLASH_VALID == 0 { return None; }
                let off = (((e & 0x7ff) as usize) << 16) | (addr & 0xffff) as usize;
                (off < self.flash.len()).then_some((&mut self.flash, off, false))
            }
            PSRAM_LOW..=0x4BFF_FFFF => {
                let e = self.psram_mmu[((addr - PSRAM_LOW) >> 16) as usize];
                if e & PSRAM_VALID == 0 { return None; }
                let off = (((e & 0x3ff) as usize) << 16) | (addr & 0xffff) as usize;
                (off < self.psram.len()).then_some((&mut self.psram, off, true))
            }
            ROM_LOW..=0x4FC1_FFFF => Some((&mut self.rom, (addr - ROM_LOW) as usize, false)),
            TCM_LOW..=0x3010_1FFF => Some((&mut self.tcm, (addr - TCM_LOW) as usize, true)),
            LP_ROM_LOW..=0x5010_3FFF => Some((&mut self.lp_rom, (addr - LP_ROM_LOW) as usize, false)),
            LP_RAM_LOW..=0x5010_FFFF => Some((&mut self.lp_ram, (addr - LP_RAM_LOW) as usize, true)),
            _ => None,
        }
    }

    #[inline]
    fn is_periph(addr: u32) -> bool {
        ((PERIPH_BASE..PERIPH_END).contains(&addr) && !(LP_ROM_LOW..LP_RAM_HIGH).contains(&addr))
            || (CLIC_BASE..CLIC_END).contains(&addr) || (CLINT_BASE..CLINT_END).contains(&addr) || (TCP_BASE..TCP_END).contains(&addr)
    }

    /// A register read: the devices see their time first, and their next deadline follows what
    /// the read changed (a FIFO popped, a flag cleared). A write gets the next round instead:
    /// what it starts (a countdown armed, a co-processor run) may not show in the deadlines.
    fn periph_read(&mut self, addr: u32, size: u32) -> u32 {
        self.deliver_devices();
        let v = self.periph_read_now(addr, size);
        self.lines_stale |= !Self::controller_only(addr);
        let b = self.device_budget();
        self.dtime.set_budget(b);
        v
    }
    fn periph_write(&mut self, addr: u32, v: u32, size: u32) {
        // Every write marks the lines for the machine to derive again (`irq_dirty`), which also
        // ends the dispatch. Most cannot move a line; when the lines were current before, derive
        // them here and keep the mark only if what the cores are offered changed (or the write
        // asks for a reset, which must stop the dispatch at its instruction). Deriving them again
        // later finds the same state, so this is exact. A write to the controller alone changes
        // no source, so it need not derive the lines while they are not stale. With per-round
        // device time (`M5EMU_EAGER_DEVICES`) every write keeps the mark, the reference.
        let before = (self.dtime.lazy() && !self.irq_dirty).then(|| self.presented());
        self.deliver_devices();
        self.periph_write_now(addr, v, size);
        if let Some(b) = before {
            if self.irq_dirty {
                if self.lines_stale || !Self::controller_only(addr) { self.refresh_lines(); }
                if self.presented() == b && !esp_soc::SocBus::sw_reset(self) { self.irq_dirty = false; }
            }
        }
        self.dtime.touch();
    }
    /// A register of the CLICs and the CPU's own blocks: its write changes no interrupt source and no routing.
    fn controller_only(addr: u32) -> bool {
        (CLIC_BASE..CLIC_END).contains(&addr) || (TCP_BASE..TCP_END).contains(&addr)
    }
    /// Derive the lines from the sources; they are current until a read or device time may have
    /// changed a source.
    pub(crate) fn refresh_lines(&mut self) { self.periph.refresh_lines(); self.lines_stale = false; }
    /// The interrupt each core is offered, as `Soc::irqs` reports it.
    pub(crate) fn presented(&self) -> [Option<u32>; 2] {
        [0, 1].map(|core| {
            let clic = &self.periph.clic[core];
            // before v3, an interrupt must be above the memory-mapped threshold too
            clic.pending().filter(|irq| self.rev.0 >= 3 || (irq >> 16) & 0xff > clic.thresh >> 24)
        })
    }

    /// The CPU clock the registers select (`clk_ll_cpu_get_*` in ESP-IDF's
    /// `hal/esp32p4/include/hal/clk_tree_ll.h`): HP_CLK_CTRL.HP_ROOT_CLK_SRC_SEL 1:0 (the crystal, the
    /// CPLL, RC_FAST) over ROOT_CLK_CTRL0's divider, 12:5 plus one and the fraction 20:13 / 28:21.
    fn cpu_hz(&mut self) -> u64 {
        let (src, div) = (self.periph.read32(0x5011_1040) & 3, self.periph.read32(0x500e_6004));
        let src = match src { 0 => 40_000_000, 1 => crate::periph::CPU_HZ, _ => esp_periph::timg::RC_FAST_HZ };
        esp_soc::cpu_clock::divided(src, (div >> 5 & 0xff) + 1, div >> 13 & 0xff, div >> 21 & 0xff)
    }
    /// Follow the CPU clock firmware selected.
    pub(crate) fn refresh_cpu_clock(&mut self) {
        let hz = self.cpu_hz();
        if self.cpu_clock.set_hz(hz) && self.debug.has("clock") {
            eprintln!("[clock] {:.6} s: CPU at {} MHz", self.cycles as f64 / crate::periph::CPU_HZ as f64, hz as f64 / 1e6);
        }
    }

    /// Deliver the device time collected since the last delivery (in the round-sized pieces'
    /// sum: every device's time is additive), then derive when the next one is due.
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
        self.lines_stale = true;
        while c > 0 { let k = c.min(u32::MAX as u64); self.devices(k as u32); c -= k; }
        true
    }
    /// The host changed something the devices see: deliver their time first, and the next round.
    pub fn host_edit(&mut self) { self.deliver_devices(); self.dtime.touch(); }

    /// CPU cycles from now until a device could do something without a register access: change
    /// an interrupt line, memory or what the board sees, or the co-processor's next turn. Early
    /// is fine, late is not; 0 is the next round.
    fn device_budget(&mut self) -> u64 {
        let board = if self.board_edges { self.board.next_deadline() } else { None };
        self.dtime.set_board(board);
        let p = &self.periph;
        if p.pmu.requested() || p.cores_reset || p.spi_exec || !p.gpio.changes.is_empty() || !p.gpio.input_changes.is_empty() || p.spi2.dma_tx_pending.is_some() || p.spi2.has_pending_transfer()
            || !p.rmt.0.done.is_empty() { return 0; }
        let timer = p.cycles_until_timer();
        self.dtime.set_timer(timer);
        let mut b = timer as u64;
        // a transmitter fed by DMA: well before 48 symbols are gone
        if p.rmt.0.is_running() && p.rmt.0.dma_room().is_some() { b = b.min(2_000); }
        let mut at = |c: Option<u64>| if let Some(c) = c { b = b.min(c) };
        at(p.usb.cycles_until_sof());
        for i2s in &p.i2s { at(i2s.cycles_until_tx_frame()); at(i2s.cycles_until_rx_frame()); }
        at(p.gdma.next_deadline());
        // the board's next event (a chip's timer, an edge it drives)
        at(board.map(|t| t.saturating_sub(self.cycles)));
        // the co-processor's next turn: the first round at which its time is due
        if self.coproc.is_some() {
            let due = (self.coproc_next_ns as u128 * crate::periph::CPU_HZ as u128).div_ceil(1_000_000_000) as u64;
            at(Some(due.saturating_sub(self.cycles)));
        }
        b
    }

    fn periph_read_now(&mut self, addr: u32, size: u32) -> u32 {
        let a = addr & !3;
        // GPIO_IN/IN1 (`soc/gpio_reg.h`): what the board's chips drive now
        if self.board_edges && matches!(a, 0x500E_003C | 0x500E_0040) { self.irq_dirty |= esp_soc::gpio::deliver_board_inputs(&mut *self.board, &mut self.periph.gpio, &mut self.gpio_events, self.cycles); }
        let w = match a {
            CLIC_BASE..=0x2080_1FFF => self.periph.clic[self.core].read(a - CLIC_BASE),
            CLINT_BASE..=0x2001_FFFF => self.periph.clint[self.core ^ (a >> 16 & 1) as usize].read(a & 0xffff),
            0x3FF1_0000..=0x3FF1_FFFF => self.periph.cache.read(a - 0x3FF1_0000),
            TCP_BASE..=0x3FF1_FFFF => self.periph.tcp.read(a - TCP_BASE),
            0x5008_C37C => self.flash_mmu[self.flash_mmu_index as usize % MMU_ENTRIES],
            0x5008_C380 => self.flash_mmu_index,
            0x5008_E37C => self.psram_mmu[self.psram_mmu_index as usize % MMU_ENTRIES],
            0x5008_E380 => self.psram_mmu_index,
            _ => self.periph.read32(a),
        };
        esp_periph::mmio::subword_load(w, addr, size)
    }

    fn periph_write_now(&mut self, addr: u32, v: u32, size: u32) {
        let a = addr & !3;
        let old = if size == 4 { 0 } else { self.periph_read(a, 4) };
        let v = match size {
            4 => v,
            _ => esp_periph::mmio::subword_store(old, addr, v, size),
        };
        match a {
            CLIC_BASE..=0x2080_1FFF => self.periph.clic[self.core].write(a - CLIC_BASE, v),
            CLINT_BASE..=0x2001_FFFF => self.periph.clint[self.core ^ (a >> 16 & 1) as usize].write(a & 0xffff, v),
            0x3FF1_0000..=0x3FF1_FFFF => self.periph.cache.write(a - 0x3FF1_0000, v),
            TCP_BASE..=0x3FF1_FFFF => self.periph.tcp.write(a - TCP_BASE, v),
            0x5008_C37C => { let i = self.flash_mmu_index as usize % MMU_ENTRIES; if self.flash_mmu[i] != v & 0x3fff { self.flash_mmu[i] = v & 0x3fff; self.mmu_changed(); } }
            0x5008_C380 => self.flash_mmu_index = v & 0x3ff,
            0x5008_E37C => { let i = self.psram_mmu_index as usize % MMU_ENTRIES; if self.psram_mmu[i] != v & 0x3fff { self.psram_mmu[i] = v & 0x3fff; self.mmu_changed(); } }
            0x5008_E380 => self.psram_mmu_index = v & 0x3ff,
            _ => {
                let old_enable = self.periph.gpio.enable;
                self.periph.write32(a, v);
                // HP_SYS_CLKRST_ROOT_CLK_CTRL0, LP_AONCLKRST_HP_CLK_CTRL: the CPU clock
                if matches!(a, 0x500e_6004 | 0x5011_1040) { self.refresh_cpu_clock(); }
                // LEDC, MCPWM, the GPIO matrix, HP_SYS_CLKRST (their clocks): what the pins' PWM signals are
                if matches!(a >> 12, 0x500D3 | 0x500C0 | 0x500C1 | 0x500E0 | 0x500E6) { self.deliver_pwm(); }
                if self.periph.spi_exec { self.run_spi(); }
                if self.periph.sdmmc.pending() { self.run_sdmmc(); }
                // a register list software started runs at once
                if a >> 12 == 0x50082 {
                    if let Some((entry, to_mem, head)) = self.periph.pau.take_start(0) { let l = self.periph.pau.layout(); esp_periph::regdma::run(self, l, entry, to_mem, head); }
                }
                // a memory-to-memory channel copies as its second half starts
                if a >> 12 == 0x50085 && self.periph.ahb_dma.inner.gdma.m2m_pending() { let mut g = std::mem::take(&mut self.periph.ahb_dma.inner.gdma); g.m2m_step(self); self.periph.ahb_dma.inner.gdma = g; }
                if a >> 12 == 0x5008A && self.periph.axi_dma.dma.inner.gdma.m2m_pending() { let mut g = std::mem::take(&mut self.periph.axi_dma.dma.inner.gdma); g.m2m_step(self); self.periph.axi_dma.dma.inner.gdma = g; }
                if self.periph.sha.dma_pending { self.sha_dma_step(); }
                if self.periph.aes.dma_pending { self.aes_dma_step(); }
                if self.periph.dsi.out.is_some() { self.send_dsi(); }
                if self.periph.dma2d.pending() || self.periph.ppa.pending() { self.run_dma2d(); }
                // a pad that starts or stops being driven low changes no level, but the board sees it
                if !self.periph.gpio.changes.is_empty() || old_enable != self.periph.gpio.enable { self.deliver_gpio_output(); }
                self.spi2_step();
            }
        }
        self.irq_dirty = true;
    }

    /// Frames the RMT's channels finished, to the pins the GPIO matrix routes their outputs to
    /// (`RMT_SIG_PAD_OUT0_IDX` = 246 and on, `soc/gpio_sig_map.h`).
    fn deliver_rmt_frames(&mut self) {
        for (ch, bits) in std::mem::take(&mut self.periph.rmt.0.done) {
            let pin = self.periph.gpio.pin_for_signal(RMT_SIG_OUT0 + ch as u32).unwrap_or(u8::MAX);
            self.board.rmt_frame(pin, &bits);
        }
    }

    /// Tell the board which pins carry which PWM signal, where that changed.
    pub(crate) fn deliver_pwm(&mut self) {
        let p = &self.periph;
        self.pwm.deliver(self.cycles, &mut *self.board, |pin| p.pwm_output(pin));
    }

    fn deliver_gpio_output(&mut self) {
        let g = &mut self.periph.gpio;
        if let Some(ev) = &mut self.gpio_events { for &(pin, level) in &g.changes { ev.push((self.cycles, pin, level)); } }
        self.pwm.speaker.gpio(self.cycles, &g.changes);
        self.board.gpio_output_at(self.cycles, &g.changes, g.enable, g.out);
        // the co-processor's enable: pulled up on the board, so high unless driven low
        // (`coproc::BOARD_ENABLE` is no pin)
        if let Some((cp, pin)) = &mut self.coproc {
            let level = |bit: u64| g.enable & bit == 0 || g.out & bit != 0;
            let high = 1u64.checked_shl(*pin as u32).map(level);
            if let Some(high) = high.filter(|&h| h != self.coproc_enable) {
                self.coproc_enable = high;
                let ns = (self.cycles as u128 * 1_000_000_000 / crate::periph::CPU_HZ as u128) as u64;
                cp.run_until_ns(ns);
                cp.set_enable(high);
            }
        }
        g.changes.clear();
    }

    /// The flash chip's JEDEC ID (RDID), as the board says which part it carries.
    pub fn set_flash_id(&mut self, id: [u8; 3]) { self.periph.flash0.0.jedec = id; self.periph.flash1.0.jedec = id; }

    /// A co-processor whose SDIO slave answers in `slot` and whose enable follows `enable_pin`
    /// (or the board, `coproc::BOARD_ENABLE`).
    pub fn attach_coprocessor(&mut self, cp: Box<dyn esp_soc::coproc::Coprocessor>, card: Box<dyn esp_periph::sdmmc::SdCard + Send>, slot: u8, enable_pin: u8) {
        if let Some(s) = self.periph.sdmmc.cards.get_mut(slot as usize) { *s = Some(card); }
        self.coproc = Some((cp, enable_pin));
        // the chip starts enabled; a board that holds it off from power-on says so now
        self.coproc_enable = true;
        self.follow_board_enable();
    }

    /// A co-processor whose enable the board drives (an IO expander's output): the level the
    /// board reports now, as soon as its parts caught up with what the firmware told them.
    fn follow_board_enable(&mut self) {
        let Some((cp, esp_soc::coproc::BOARD_ENABLE)) = &mut self.coproc else { return };
        let Some(level) = self.board.coprocessor_enable() else { return };
        if level == self.coproc_enable { return; }
        self.coproc_enable = level;
        let ns = (self.cycles as u128 * 1_000_000_000 / crate::periph::CPU_HZ as u128) as u64;
        cp.run_until_ns(ns);
        cp.set_enable(level);
    }

    /// The co-processor restarts now, by a pulse on its enable from outside this chip.
    pub(crate) fn pulse_coprocessor(&mut self) -> Result<(), String> {
        let ns = (self.cycles as u128 * 1_000_000_000 / crate::periph::CPU_HZ as u128) as u64;
        match (&mut self.coproc, self.board.coprocessor()) {
            (Some((cp, _)), _) => { cp.run_until_ns(ns); cp.pulse_enable() }
            (None, Some(w)) => Err(format!("the board's {} has no firmware (--coprocessor FILE)", w.soc)),
            (None, None) => Err("this device has no co-processor".into()),
        }
    }

    /// The co-processor runs in turns with this chip, `COPROC_SLICE_NS` at a time.
    fn advance_coprocessor(&mut self) {
        let Some((cp, _)) = &mut self.coproc else { return };
        let ns = (self.cycles as u128 * 1_000_000_000 / crate::periph::CPU_HZ as u128) as u64;
        if ns < self.coproc_next_ns { return; }
        cp.run_until_ns(ns);
        self.coproc_next_ns = ns + COPROC_SLICE_NS;
        self.poll_sd_cards();
    }

    /// The cards' interrupt lines: into the host's status, and onto the pad its slot-1 DAT1 is
    /// routed to. DAT1 has a pull-up on the board and an SDIO card pulls it low to interrupt;
    /// ESP-IDF reads the pad before it waits (`sdmmc_host_io_int_wait`), so a pad that read low
    /// would look like an interrupt that never ends. Slot 1 reaches its pads through the GPIO
    /// matrix: the pad is the one GPIO_FUNC3_IN_SEL_CFG (0x164, SD_CARD_CDATA1_2_PAD_IN_IDX = 3,
    /// `gpio_sig_map.h`) selects, with SIG3_IN_SEL (bit 7) set (`register/hw_ver1/soc/gpio_reg.h`).
    fn poll_sd_cards(&mut self) {
        if self.periph.sdmmc.poll_cards() { self.irq_dirty = true; }
        let Some(irq) = self.periph.sdmmc.card_irq(1) else { return };
        let sel = self.periph.gpio.read(0x164);
        if sel & 0x80 != 0 && self.periph.gpio.set_input((sel & 0x3f) as u8, !irq) { self.irq_dirty = true; }
    }

    /// A flash command through FLASH_SPI1, a PSRAM command through PSRAM_MSPI1.
    /// The SD/MMC host's command and its data, through memory as the IDMAC sees it.
    fn run_sdmmc(&mut self) {
        let mut host = std::mem::take(&mut self.periph.sdmmc);
        host.run(self);
        self.periph.sdmmc = host;
        self.irq_dirty = true;
    }

    /// A packet the DSI host sent: to the panel, and its answer back into the read FIFO.
    fn send_dsi(&mut self) {
        let Some((dt, data)) = self.periph.dsi.out.take() else { return };
        if dt & 0x3f == 0x37 { self.periph.dsi.max_return = (data[0] as usize | (data[1] as usize) << 8).max(1); return; }
        let answer = self.board.dsi_packet(dt, &data, self.periph.dsi.max_return);
        if matches!(dt & 0x3f, 0x04 | 0x14 | 0x24 | 0x06) { self.periph.dsi.respond(&answer); }
    }

    fn run_dma2d(&mut self) {
        let mut d = std::mem::take(&mut self.periph.dma2d);
        let mut ppa = std::mem::take(&mut self.periph.ppa);
        d.run(self, &mut ppa);
        self.periph.dma2d = d;
        self.periph.ppa = ppa;
        self.irq_dirty = true;
    }

    /// The AXI DMA's transfers: a finished linked list is the picture the DSI bridge sends; a
    /// channel reading the CSI bridge gets the camera's next frame through the ISP.
    fn advance_gdma(&mut self, cycles: u64) {
        if self.periph.gdma.next_deadline().is_none() { return; }
        let mut g = std::mem::replace(&mut self.periph.gdma, crate::dsi::DwGdma::new(0));
        let done = g.advance(cycles, self);
        self.periph.gdma = g;
        for d in done {
            self.irq_dirty = true;
            match d {
                crate::dsi::Done::Frame(frame) => {
                    let (w, h) = self.periph.dsi.video_size();
                    if w == 0 || h == 0 { continue; }
                    if let Some(px) = self.periph.dsi.pixel_format().to_rgb565(&frame, w as usize, h as usize) { self.board.lcd_frame(w, h, &px); }
                }
                crate::dsi::Done::Csi { ch, dar, max } => {
                    // nothing streams while the bridge is off or the sensor is not: the channel waits
                    let frame = if self.periph.csi.enabled() { self.board.camera_frame() } else { None };
                    let Some((w, h, raw)) = frame else { self.periph.gdma.retry(ch); continue };
                    let out = self.periph.isp.process(&raw, w as usize, h as usize);
                    // the bridge is the flow controller (`DW_GDMA_FLOW_CTRL_SRC`): the frame's
                    // length, not BLOCK_TS, ends the block
                    if self.periph.csi.debug { eprintln!("[csi] frame {w}x{h}, {} bytes to {dar:#010x} (block {max})", out.len()); }
                    esp_periph::sdmmc::DmaMemory::write(self, dar, &out);
                    self.periph.gdma.csi_done(ch);
                }
            }
        }
    }

    fn run_spi(&mut self) {
        self.periph.spi_exec = false;
        let mut none = Vec::new();
        self.periph.flash1.0.execute(&mut self.flash, &mut none);
        self.periph.psram1.0.execute(&mut none, &mut self.psram);
        use esp_periph::spi_mem::DirtyMem;
        let dirty: Vec<_> = std::mem::take(&mut self.periph.flash1.0.dirty).into_iter().chain(std::mem::take(&mut self.periph.psram1.0.dirty)).collect();
        for (mem, off, len) in dirty { self.pages.written(if mem == DirtyMem::Flash { SRC_FLASH } else { SRC_PSRAM }, off, len); }
    }

    pub fn write_flash(&mut self, offset: usize, data: &[u8]) -> Result<(), String> {
        let target = self.flash.get_mut(offset..).and_then(|tail| tail.get_mut(..data.len())).ok_or("flash image too large")?;
        target.copy_from_slice(data);
        self.pages.written(SRC_FLASH, offset, data.len());
        Ok(())
    }

    pub fn load_bytes(&mut self, addr: u32, data: &[u8]) -> Result<(), String> {
        // the ROM ELF links its .eh_frame into the flash window; nothing reads it
        if (FLASH_LOW..FLASH_HIGH).contains(&addr) { return Ok(()); }
        for (i, b) in data.iter().enumerate() {
            let a = addr.wrapping_add(i as u32);
            match self.resolve(a) {
                Some((buf, off, _)) if off < buf.len() => buf[off] = *b,
                _ => return Err(format!("load: address {:#010x} not mapped", a)),
            }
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

    /// The RMT's channels with DMA (AHB DMA peripheral 10, `SOC_GDMA_TRIG_PERIPH_RMT0`): symbols into the
    /// transmitter's memory as it has room, received ones out, the end of a reception as the list's end.
    fn rmt_dma_step(&mut self) {
        const RMT: u32 = 10;
        if let (Some(room), Some(ch)) = (self.periph.rmt.0.dma_room(), self.periph.ahb_dma.inner.gdma.out_channel_for(RMT)) {
            let mut c = self.periph.ahb_dma.inner.gdma.out[ch];
            let before = c.int_raw;
            let bytes = c.pull(self, room * 4, false);
            self.periph.ahb_dma.inner.gdma.out[ch] = c;
            self.irq_dirty |= c.int_raw != before;
            self.periph.rmt.0.dma_symbols(bytes.chunks_exact(4).map(|w| u32::from_le_bytes(w.try_into().unwrap())));
        }
        if let Some((words, end)) = self.periph.rmt.0.dma_received() {
            if let Some(ch) = self.periph.ahb_dma.inner.gdma.in_channel_for(RMT) {
                let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
                let mut c = self.periph.ahb_dma.inner.gdma.inp[ch];
                c.push(self, &bytes, 0, end);
                self.periph.ahb_dma.inner.gdma.inp[ch] = c;
                self.irq_dirty = true;
            }
        }
    }

    fn devices(&mut self, cycles: u32) {
        if self.periph.spi_exec { self.run_spi(); }
        self.poll_sd_cards();
        self.advance_gdma(cycles as u64);
        self.advance_coprocessor();
        self.i2s_step(cycles as u64);
        self.periph.tick(cycles as u64);
        self.rmt_dma_step();
        // a duty written earlier takes effect at the timer's overflow, a fade's steps at theirs
        let p = &self.periph;
        self.pwm.deliver_if_latched(p.ledc.latched, self.cycles, &mut *self.board, |pin| p.pwm_output(pin));
        self.deliver_rmt_frames();
        // the board's parts act when one of them is due and at least every BOARD_STEP (what a
        // chip drives after the firmware talked to it, a touch scan); reads of GPIO_IN catch up
        if self.board_edges && (self.board.next_deadline().is_some_and(|at| at <= self.cycles) || self.cycles >= self.board_at + BOARD_STEP) {
            self.board_at = self.cycles;
            self.irq_dirty |= esp_soc::gpio::deliver_board_inputs(&mut *self.board, &mut self.periph.gpio, &mut self.gpio_events, self.cycles);
            self.follow_board_enable();
        }
        if !self.periph.gpio.changes.is_empty() { self.deliver_gpio_output(); }
        self.spi2_step();
    }

    /// GP-SPI2: its data phase through the AXI DMA, then the transfer to the board, after the GPIO
    /// edges that preceded it (a display's D/C line is a GPIO set right before each transaction).
    fn spi2_step(&mut self) {
        if self.periph.spi2.dma_tx_pending.is_some() { self.spi2_dma_tx(); }
        if !self.periph.spi2.has_pending_transfer() { return; }
        if !self.periph.gpio.changes.is_empty() { self.deliver_gpio_output(); }
        let Some(transfer) = self.periph.spi2.take_transfer() else { return };
        let rx = if self.board.uses_spi_pins() {
            let pins = self.spi2_pins();
            let (pre, data) = transfer.tx.split_at(transfer.pre_len.min(transfer.tx.len()));
            let tx_bits = if transfer.mosi { transfer.data_bits.min(data.len() * 8) } else { 0 };
            self.board.spi_exchange(&esp_soc::board::SpiTransfer { host: 2, pins, pre, pre_bits: pre.len() * 8, dummy_bits: transfer.dummy_bits,
                                                                tx: data, tx_bits, rx_bits: transfer.rx_len * 8, full_duplex: transfer.full_duplex, cs_keep: transfer.cs_keep })
        } else {
            self.board.spi_transfer(2, &transfer.tx, transfer.rx_len)
        };
        // in full duplex the host hears its own MOSI when the matrix takes MISO from that pad
        let looped = transfer.full_duplex && transfer.mosi && transfer.rx_len > 0 && self.periph.gpio.loops(54, 55);
        let rx = if looped { transfer.tx[transfer.pre_len.min(transfer.tx.len())..].to_vec() } else { rx };
        // DMA_RX_ENA: the received bytes go into the AXI DMA's list
        if transfer.dma_rx && transfer.rx_len > 0 {
            let mut g = std::mem::take(&mut self.periph.axi_dma.dma.inner.gdma);
            g.receive(AXI_DMA_SPI2, &rx, transfer.rx_len, self);
            self.periph.axi_dma.dma.inner.gdma = g;
        }
        self.periph.spi2.finish_transfer(transfer, &rx);
    }




    /// AES through its DMA channels (`esp_periph::Gdma::aes_step`), in the round that has both started.
    fn aes_dma_step(&mut self) {
        let (mut g, mut aes) = (std::mem::take(&mut self.periph.axi_dma.dma.inner.gdma), std::mem::take(&mut self.periph.aes));
        self.irq_dirty |= g.aes_step(AXI_DMA_AES, &mut aes, self);
        self.periph.axi_dma.dma.inner.gdma = g;
        self.periph.aes = aes;
    }
    /// The same for the SHA accelerator (`esp_periph::Gdma::sha_step`).
    fn sha_dma_step(&mut self) {
        let (mut g, mut sha) = (std::mem::take(&mut self.periph.axi_dma.dma.inner.gdma), std::mem::take(&mut self.periph.sha));
        self.irq_dirty |= g.sha_step(AXI_DMA_SHA, &mut sha, self);
        self.periph.axi_dma.dma.inner.gdma = g;
        self.periph.sha = sha;
    }

    fn spi2_dma_tx(&mut self) {
        let Some(bits) = self.periph.spi2.dma_tx_pending else { return };
        let want = (bits as usize).div_ceil(8);
        let Some(ch) = self.periph.axi_dma.dma.inner.gdma.out_channel_for(AXI_DMA_SPI2) else { return };   // not started yet: the next round retries
        let mut c = self.periph.axi_dma.dma.inner.gdma.out[ch];
        let data = c.pull(self, want, false);
        self.periph.axi_dma.dma.inner.gdma.out[ch] = c;
        self.periph.spi2.complete_dma_tx(&data);
    }

    /// The pads GP-SPI2 drives, from the GPIO matrix (`GPIO_FUNCn_OUT_SEL_CFG` at 0x558 + 4n): its
    /// clock, its MOSI while the transfer has one, and the chip selects it drives (CS0 unless
    /// `SPI_MISC` disables it) or that are GPIOs driven low.
    fn spi2_pins(&mut self) -> esp_soc::board::SpiPins {
        let user = self.periph.spi2.read(0x10);
        let misc = self.periph.spi2.read(0x20);
        let (enable, out) = (self.periph.gpio.enable, self.periph.gpio.out);
        let mut pins = esp_soc::board::SpiPins::default();
        for n in 0..PADS {
            let sel = self.periph.gpio.read(0x558 + 4 * n as u32) & 0x1ff;
            let bit = 1u64 << n;
            if sel == SPI2_CLK { pins.sclk |= bit; }
            if sel == SPI2_D && user & (1 << 31 | 1 << 30 | 1 << 27) != 0 { pins.mosi |= bit; }
            if sel == SPI2_CS0 && misc & (1 | 1 << 7) == 0 { pins.cs |= bit; }
            if sel == SIG_GPIO_OUT && enable & bit != 0 && out & bit == 0 { pins.cs |= bit; }
        }
        // MISO: the pad GPIO_FUNC54_IN_SEL_CFG (0x158 + 4 * 54, `soc/gpio_reg.h`) routes in, when the matrix is used (SIG_IN_SEL, bit 7)
        if user & (1 << 28) != 0 {
            let in_sel = self.periph.gpio.read(0x158 + 4 * SPI2_Q);
            if in_sel & (1 << 7) != 0 { pins.miso = Some((in_sel & 0x3f) as u8); }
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

#[cfg(test)]
mod tests {
    use super::*;
    use emu_core::Bus;

    /// ESP-IDF waits for the PSRAM controller's FIFOs to be empty before a light sleep.
    #[test]
    fn the_psram_controller_reads_idle() {
        let mut bus = SocBus::new(1 << 20, 1 << 20, [0; 6], (1, 0));
        assert_eq!(bus.read32(0x5008_e178).unwrap(), 0xfc00_0000);
    }
}
