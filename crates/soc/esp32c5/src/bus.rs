//! ESP32-C5 memory map (`include/soc/soc.h`, `include/soc/ext_mem_defs.h`).
//!
//! One address space for instructions and data: the 320 KB mask ROM at `0x4000_0000`, 384 KB of
//! HP SRAM at `0x4080_0000`, 16 KB of LP SRAM at `0x5000_0000`, and one 32 MB cache window at
//! `0x4200_0000` behind a 512-entry MMU whose entries point at flash or PSRAM pages: bits 8:0 the
//! page, bit 9 PSRAM, bit 10 valid (`SOC_MMU_ACCESS_SPIRAM`, `SOC_MMU_VALID`). The MMU is
//! programmed through SPI0's item index / content registers, as on the C6.

use crate::periph::{Peripherals, CLIC_BASE, CLIC_END, CLINT_BASE, CLINT_END, PERIPH_BASE, PERIPH_END};
use emu_core::bus::{FastMem, TlbEntry};
use emu_core::pagemap::PageMap;
use riscv_rv32::bus::{Bus, Fault};

/// GPIO matrix output signal of RMT TX channel 0 on the C5 (`soc/gpio_sig_map.h`, RMT_SIG_OUT0_IDX); channel n is this + n.
const RMT_SIG_OUT0: u32 = 64;

/// The C5's GPIO matrix to the shared pin-route decoder: 29 pads, matrix input select at bit 8,
/// OUT_SEL and OUT_INV in bits 9:0 (`register/soc/gpio_reg.h`).
pub const PINS: esp_soc::pins::ChipPins = esp_soc::pins::ChipPins { valid: (1 << 29) - 1, input_select: 0x100, output_mask: 0x3ff };
/// GP-SPI2's matrix signals CLK, Q (MISO), D (MOSI), CS0..CS5 (`include/soc/gpio_sig_map.h`) and
/// the plain-GPIO output signal.
const SPI2_SIGNALS: [u32; 9] = [56, 57, 58, 61, 101, 102, 103, 104, 105];
const SIG_GPIO_OUT: u32 = 256;
/// SPI2 on its IO_MUX pads, function 2: CLK GPIO6, D GPIO7, Q GPIO2, CS0 GPIO10 (`io_mux_reg.h`).
const SPI2_NATIVE: &[(u32, usize, usize, usize, &[usize])] = &[(2, 6, 7, 2, &[10])];
/// The AHB DMA peripheral number of SPI2 (`SOC_GDMA_TRIG_PERIPH_SPI2`, esp_hal_dma's `gdma_channel.h`).
const GDMA_SPI2: u32 = 1;
/// The AES block's AHB DMA trigger (`SOC_GDMA_TRIG_PERIPH_AES0`, ESP-IDF v5.5 `gdma_channel.h`).
const GDMA_AES: u32 = 6;

pub const ROM_LOW: u32 = 0x4000_0000;
pub const ROM_HIGH: u32 = 0x4005_0000;
pub const SRAM_LOW: u32 = 0x4080_0000;
pub const SRAM_HIGH: u32 = 0x4086_0000;
pub const LP_SRAM_LOW: u32 = 0x5000_0000;
pub const LP_SRAM_HIGH: u32 = 0x5000_4000;
pub const CACHE_LOW: u32 = 0x4200_0000;
pub const CACHE_HIGH: u32 = 0x4400_0000;
pub const MMU_ENTRIES: usize = 512;
pub const MMU_VALID: u32 = 1 << 10;
pub const MMU_PSRAM: u32 = 1 << 9;
/// SPI0 registers the MMU is driven through (`SPI_MEM_MMU_ITEM_CONTENT_REG` etc.)
pub const SPI_MMU_ITEM_CONTENT: u32 = 0x37c;
pub const SPI_MMU_ITEM_INDEX: u32 = 0x380;
pub const SPI_MMU_POWER_CTRL: u32 = 0x384;
/// The memories, as `PageMap` sources.
const SRC_SRAM: u32 = 0; const SRC_ROM: u32 = 1; const SRC_LP: u32 = 2; const SRC_FLASH: u32 = 3; const SRC_PSRAM: u32 = 4;

#[derive(emu_snap::Snap)]
pub struct SocBus {
    pub rom: Vec<u8>,
    pub sram: Vec<u8>,
    pub lp_sram: Vec<u8>,
    pub flash: Vec<u8>,
    pub psram: Vec<u8>,
    pub mmu: [u32; MMU_ENTRIES],
    pub mmu_index: u32,
    /// SPI_MEM_MMU_POWER_CTRL: bits 4:3 select the page size (0 = 64 KB, 1 = 32, 2 = 16, 3 = 8)
    pub mmu_power_ctrl: u32,
    pub periph: Peripherals,
    pub board: esp_soc::Board,
    pub cycles: u64,
    pub last_fault: Option<(u32, bool)>,
    pub irq_dirty: bool,
    /// A source may have changed since the lines were last derived (by a read or device time).
    pub lines_stale: bool,
    pub gpio_events: Option<Vec<(u64, u8, bool)>>,
    pub debug: esp_soc::DebugFlags,
    /// `--debug pcs`: instructions executed per 64-byte block of code, reported at the end
    pub pc_hist: Option<std::collections::HashMap<u32, u64>>,
    pub(crate) pwm: esp_soc::board::PwmPins,
    pub(crate) i2s_loop: esp_soc::audio::I2sLoop,
    board_edges: bool,
    /// The pads GP-SPI2 drives as chip selects that the board was last told are high
    reported_cs: u64,
    /// the packet-level BLE controller in place of the chip's own, at its native transport
    /// (`--ble` with the application's ELF: `esp32c6::ble`, the same entry points as the C6's)
    pub ble: esp32c6::ble::Ble,
    /// the phone's GATT client (`ble connect|discover|read ...`) without `--ble`: the world's
    /// central connects to the chip's own controller on the air
    pub air_host: esp_soc::ble::peer::AirHost,
    /// the software TLB and write versions of the memories (`emu_core::pagemap`): whatever changes
    /// `mmu`, `mmu_power_ctrl` or a buffer's size must call `mmu_changed` or `memory_resized`
    pages: PageMap,
    /// device time not delivered yet (`esp_soc::devtime`): delivered at the devices' next
    /// deadline (`device_budget`), at a register access, and at the round after one
    pub dtime: esp_soc::devtime::DeviceTime,
    /// what the cores' cycles take at the CPU clock firmware selected
    pub cpu_clock: esp_soc::cpu_clock::CpuClock,
}

/// eFuse PSRAM_CAP for an in-package PSRAM of this many bytes: 0 none, 1 2 MB, 2 4 MB, 3 8 MB
/// (`EFUSE_PSRAM_CAP`; the values are those of `esp_efuse_table.csv`'s comment, a guess beyond 8 MB).
pub fn psram_cap(bytes: usize) -> u32 { match bytes >> 20 { 0 => 0, 1..=2 => 1, 3..=4 => 2, _ => 3 } }

impl SocBus {
    /// The hottest code blocks, for `--debug pcs`.
    pub fn pc_report(&self) -> String {
        let Some(h) = &self.pc_hist else { return String::new() };
        let c = &self.periph.clic;
        let lines: Vec<String> = (0..crate::periph::CLIC_LINES).filter(|&i| c.ctrl[i] & 0x101 != 0)
            .map(|i| format!("{}:{}{}{:02x}", i, if c.ctrl[i] & 1 != 0 { "P" } else { "" }, if c.ctrl[i] & 0x100 != 0 { "E" } else { "" }, c.ctrl[i] >> 24)).collect();
        let routed: Vec<String> = (0..crate::periph::src::COUNT).filter(|&s| self.periph.intmtx.map[s] != 0).map(|s| format!("{}->{}", s, self.periph.intmtx.map[s])).collect();
        let st = &self.periph.systimer;
        let head = format!("[emu] systimer conf {:08x} unit {:?} target {:x?} tconf {:08x?} ena {:x} raw {:x}\n", st.conf, st.unit, st.target, st.target_conf, st.int_ena, st.int_raw) + &format!("[emu] clic lines {} pending {:?}; routes {}; status {:08x?}", lines.join(" "), c.pending(), routed.join(" "), self.periph.intmtx.status);
        let mut v: Vec<_> = h.iter().collect();
        v.sort_by(|a, b| b.1.cmp(a.1));
        std::iter::once(head).chain(v.iter().take(16).map(|(pc, n)| format!("[emu] pcs {:#010x}: {}", pc, n))).collect::<Vec<_>>().join("\n")
    }

    pub fn new(flash_size: usize, psram_size: usize, mac: [u8; 6]) -> Self {
        SocBus {
            rom: vec![0; (ROM_HIGH - ROM_LOW) as usize],
            sram: vec![0; (SRAM_HIGH - SRAM_LOW) as usize],
            lp_sram: vec![0; (LP_SRAM_HIGH - LP_SRAM_LOW) as usize],
            flash: vec![0xff; flash_size],
            psram: vec![0; psram_size],
            mmu: [0; MMU_ENTRIES], mmu_index: 0, mmu_power_ctrl: 0,
            periph: Peripherals::new(mac, psram_cap(psram_size)), board: Box::new(esp_soc::NoBoard),
            cycles: 0, last_fault: None, irq_dirty: true, lines_stale: true, gpio_events: None, debug: Default::default(), pc_hist: None, pwm: esp_soc::board::PwmPins::new(29, crate::periph::CPU_HZ), board_edges: false, reported_cs: 0, ble: Default::default(), air_host: Default::default(),
            pages: PageMap::new(&[0; 5]), dtime: Default::default(), cpu_clock: esp_soc::cpu_clock::CpuClock::new(crate::periph::CPU_HZ), i2s_loop: Default::default(),
        }.with_pages()
    }

    fn with_pages(mut self) -> Self { self.memory_resized(); self.refresh_cpu_clock(); self }
    /// A buffer was replaced: size the version table again.
    pub fn memory_resized(&mut self) {
        let sizes = [self.sram.len(), self.rom.len(), self.lp_sram.len(), self.flash.len(), self.psram.len()];
        self.pages.resize(&sizes);
    }
    /// The MMU maps the cache window differently.
    pub fn mmu_changed(&mut self) { self.pages.remapped(1 << SRC_FLASH | 1 << SRC_PSRAM); }

    #[inline(always)]
    fn buf(&self, src: u32) -> &[u8] {
        match src { SRC_SRAM => &self.sram, SRC_ROM => &self.rom, SRC_LP => &self.lp_sram, SRC_FLASH => &self.flash, _ => &self.psram }
    }
    #[inline(always)]
    fn buf_mut(&mut self, src: u32) -> &mut Vec<u8> {
        match src { SRC_SRAM => &mut self.sram, SRC_ROM => &mut self.rom, SRC_LP => &mut self.lp_sram, SRC_FLASH => &mut self.flash, _ => &mut self.psram }
    }
    /// The mapping of `addr` from the TLB, filled from the memory map (as `resolve` reads it) on a miss.
    #[inline(always)]
    fn lookup(&mut self, addr: u32) -> Option<TlbEntry> {
        match self.pages.get(addr) { Some(e) => Some(e), None => self.tlb_fill(addr) }
    }
    #[inline(never)]
    fn tlb_fill(&mut self, addr: u32) -> Option<TlbEntry> {
        let page = addr & !0xffff;
        // a fixed region [lo, hi) of `src` from offset 0, clipped to this 64 KiB page
        let region = |lo: u32, hi: u32, src: u32, w: bool| { let a = page.max(lo); (a, (page + 0x1_0000).min(hi), a - lo, src, w) };
        let (lo, hi, off, src, w) = match addr {
            SRAM_LOW..=0x4085_FFFF => region(SRAM_LOW, SRAM_HIGH, SRC_SRAM, true),
            ROM_LOW..=0x4004_FFFF => region(ROM_LOW, ROM_HIGH, SRC_ROM, false),
            LP_SRAM_LOW..=0x5000_3FFF => region(LP_SRAM_LOW, LP_SRAM_HIGH, SRC_LP, true),
            CACHE_LOW..=0x43FF_FFFF => {
                let shift = self.page_shift();
                let idx = ((addr - CACHE_LOW) >> shift) as usize;
                let entry = *self.mmu.get(idx)?;
                if entry & MMU_VALID == 0 { return None; }
                let size = 1u32 << shift;
                let off = (entry & 0x1ff) << shift;
                let (src, w) = if entry & MMU_PSRAM != 0 { (SRC_PSRAM, true) } else { (SRC_FLASH, false) };
                // a page the memory ends inside is left to `resolve`
                if off as usize + size as usize > self.buf(src).len() { return None; }
                (addr & !(size - 1), (addr & !(size - 1)) + size, off, src, w)
            }
            _ => return None,
        };
        let base = self.buf_mut(src).as_mut_ptr().wrapping_add(off as usize);
        Some(self.pages.insert(lo, hi, base, off, src, w))
    }
    /// Bytes at `addr` changed behind the TLB's back (loaders, DMA, a store that crossed mappings).
    fn written_at(&mut self, addr: u32, len: usize) {
        for a in (0..len as u32).map(|i| addr.wrapping_add(i)) { if let Some(e) = self.lookup(a) { self.pages.bump(&e, a, 1); } }
    }

    /// Attach the board's I2C devices and restore the inputs it drives.
    pub fn attach_board_devices(&mut self) {
        self.board.set_time_base(crate::periph::CPU_HZ);    // the board counts time in this bus's cycles
        self.board_edges = self.board.uses_gpio_edges();
        self.pwm.speaker.attach(&*self.board);
        for (bus, address, device) in self.board.i2c_devices() {
            if bus == 0 { self.periph.i2c.attach(address, device); }
        }
        self.irq_dirty |= { let (up, down) = self.board.board_pulls(); self.periph.gpio.0.set_board_pulls(up, down) | self.periph.gpio.0.set_board_wires(self.board.board_wires()) };
        for (pin, level) in self.board.input_levels() {
            self.irq_dirty |= self.periph.gpio.0.set_input(pin, level);
        }
        for pin in self.board.released_inputs() { esp_soc::SocBus::gpio_release_input(self, pin); }
    }

    /// log2 of the MMU page size
    #[inline]
    pub fn page_shift(&self) -> u32 { 16 - ((self.mmu_power_ctrl >> 3) & 3) }

    /// Resolve to (buffer, offset, writable). The cache window goes through the MMU.
    fn resolve(&mut self, addr: u32) -> Option<(&mut Vec<u8>, usize, bool)> {
        match addr {
            SRAM_LOW..=0x4085_FFFF => Some((&mut self.sram, (addr - SRAM_LOW) as usize, true)),
            ROM_LOW..=0x4004_FFFF => Some((&mut self.rom, (addr - ROM_LOW) as usize, false)),
            LP_SRAM_LOW..=0x5000_3FFF => Some((&mut self.lp_sram, (addr - LP_SRAM_LOW) as usize, true)),
            CACHE_LOW..=0x43FF_FFFF => {
                let shift = self.page_shift();
                let idx = ((addr - CACHE_LOW) >> shift) as usize;
                if idx >= MMU_ENTRIES { return None; }
                let entry = self.mmu[idx];
                if entry & MMU_VALID == 0 { return None; }
                let off = (((entry & 0x1ff) as usize) << shift) + (addr & ((1 << shift) - 1)) as usize;
                if entry & MMU_PSRAM != 0 {
                    if off < self.psram.len() { Some((&mut self.psram, off, true)) } else { None }
                } else if off < self.flash.len() { Some((&mut self.flash, off, false)) } else { None }
            }
            _ => None,
        }
    }

    #[inline]
    fn is_periph(addr: u32) -> bool {
        (PERIPH_BASE..PERIPH_END).contains(&addr) || (CLIC_BASE..CLIC_END).contains(&addr) || (CLINT_BASE..CLINT_END).contains(&addr)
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
    /// A register of the CLIC: its write changes no interrupt source and no routing.
    fn controller_only(addr: u32) -> bool {
        (CLIC_BASE..CLIC_END).contains(&addr)
    }
    /// Derive the lines from the sources; they are current until a read or device time may have
    /// changed a source.
    pub(crate) fn refresh_lines(&mut self) { self.periph.refresh_lines(); self.lines_stale = false; }
    /// The interrupt each core is offered, as `Soc::irqs` reports it.
    pub(crate) fn presented(&self) -> [Option<u32>; 1] {
        [self.periph.clic.pending()]
    }

    /// The CPU clock PCR selects (`clk_ll_cpu_get_*` in ESP-IDF's
    /// `hal/esp32c5/include/hal/clk_tree_ll.h`): SYSCLK_CONF.SOC_CLK_SEL 17:16 (the 48 MHz crystal,
    /// RC_FAST, the PLL's 160 and 240 MHz) over CPU_FREQ_CONF.CPU_DIV_NUM 7:0 plus one.
    fn cpu_hz(&mut self) -> u64 {
        let (sysclk, freq) = (self.periph.read32(0x6009_6110), self.periph.read32(0x6009_6118));
        [48_000_000, esp_periph::timg::RC_FAST_HZ, 160_000_000, 240_000_000][(sysclk >> 16 & 3) as usize] / ((freq & 0xff) as u64 + 1)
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
    /// an interrupt line, memory or what the board sees. Early is fine, late is not; 0 is the
    /// next round, for work that is retried at every round until it can go ahead.
    fn device_budget(&mut self) -> u64 {
        let board = if self.board_edges { self.board.next_deadline() } else { None };
        self.dtime.set_board(board);
        let p = &self.periph;
        if p.pmu.requested() || p.spi_exec || p.spi2.dma_tx_pending.is_some() || p.aes.dma_pending || p.sha.dma_pending || p.spi2.has_pending_transfer()
            || !p.gpio.0.changes.is_empty() || !p.gpio.0.input_changes.is_empty() || !p.wifi_mac.tx_pending.is_empty() || p.sdio.needs_service() || p.ble_sec.pending || p.ble.pending
            || !p.rmt.rmt.done.is_empty() { return 0; }
        const APB: u64 = emu_core::clock::divider(&crate::periph::Peripherals::CLOCKS, emu_core::ClockDomain::Apb);
        let per_us = crate::periph::CPU_HZ / 1_000_000;
        let now = self.cycles;
        let until_us = |us: u64| (us * per_us).saturating_sub(now);
        let timer = p.cycles_until_timer();
        self.dtime.set_timer(timer);
        let mut b = timer as u64;
        for c in [p.usb.cycles_until_sof(), p.i2s.cycles_until_tx_frame(), p.i2s.cycles_until_rx_frame(),
                  p.ledc.apb_ticks_until_event().map(|t| t.saturating_sub(1) * APB),
                  p.wifi_mac.tx_completing.iter().map(|e| until_us(e.0)).min(),
                  p.wifi_mac.air.has_ap().then(|| world::Air::next_event_us(&p.wifi_mac.air).map(until_us)).flatten(),
                  board.map(|t| t.saturating_sub(now))].into_iter().flatten() {
            b = b.min(c);
        }
        b
    }

    fn periph_read_now(&mut self, addr: u32, size: u32) -> u32 {
        let a = addr & !3;
        let w = if a < PERIPH_BASE {
            self.periph.cpu_sub_read(a)
        } else if (a & !0xfff) == PERIPH_BASE + 0x2000 && matches!(a & 0xfff, SPI_MMU_ITEM_CONTENT | SPI_MMU_ITEM_INDEX | SPI_MMU_POWER_CTRL) {
            match a & 0xfff {
                SPI_MMU_ITEM_CONTENT => self.mmu[(self.mmu_index as usize) & (MMU_ENTRIES - 1)],
                SPI_MMU_ITEM_INDEX => self.mmu_index,
                _ => self.mmu_power_ctrl,
            }
        } else {
            self.periph.read32(a)
        };
        esp_periph::mmio::subword_load(w, addr, size)
    }

    fn periph_write_now(&mut self, addr: u32, v: u32, size: u32) {
        let a = addr & !3;
        let merge = |old: u32| match size {
            4 => v,
            _ => esp_periph::mmio::subword_store(old, addr, v, size),
        };
        if a < PERIPH_BASE {
            let old = self.periph.cpu_sub_read(a);
            self.periph.cpu_sub_write(a, merge(old));
            self.irq_dirty = true;
            return;
        }
        if (a & !0xfff) == PERIPH_BASE + 0x2000 {
            let i = (self.mmu_index as usize) & (MMU_ENTRIES - 1);
            match a & 0xfff {
                SPI_MMU_ITEM_CONTENT => { let v = merge(self.mmu[i]) & 0xfff; if self.mmu[i] != v { self.mmu[i] = v; self.mmu_changed(); } return; }
                SPI_MMU_ITEM_INDEX => { self.mmu_index = merge(self.mmu_index) & 0x1ff; return; }
                SPI_MMU_POWER_CTRL => { let v = merge(self.mmu_power_ctrl); if self.mmu_power_ctrl != v { self.mmu_power_ctrl = v; self.mmu_changed(); } return; }
                _ => {}
            }
        }
        let v = if size == 4 { v } else { merge(self.periph.read32(a)) };
        let gpio = &self.periph.gpio.0;
        let old_drive = (gpio.enable, gpio.out);
        self.periph.write32(a, v);
        // PCR_SYSCLK_CONF, PCR_CPU_FREQ_CONF: the CPU clock
        if matches!(a, 0x6009_6110 | 0x6009_6118) { self.refresh_cpu_clock(); }
        if self.periph.sdio.needs_service() { self.service_sdio(); }
        if self.periph.ble_sec.pending { let mut c = std::mem::take(&mut self.periph.ble_sec); c.run(self); self.periph.ble_sec = c; }
        let g = &mut self.periph.gpio.0;
        // A pin that starts to be driven is an edge for the board even when it is driven low:
        // the shared model reports changes of `out & enable`, which a low pin coming out of
        // high impedance is not, and a display's D/C line is exactly that before the first command.
        let started = g.enable & !old_drive.0 & !g.out & ((1u64 << crate::periph::GPIO_PINS) - 1);
        for pin in (0..64u8).filter(|p| started & (1 << p) != 0) { if !g.changes.iter().any(|&(q, _)| q == pin) { g.changes.push((pin, false)); } }
        // a matrix write may route a pad to a chip select or away from one
        if old_drive != (g.enable, g.out) || ((0x6009_1000..0x6009_2000).contains(&a) && self.spi_cs_pads() != self.reported_cs) { self.deliver_gpio_output(); }
        // a LEDC, MCPWM or matrix write may have changed what PWM a pin carries, and so may their clocks
        if (0x6000_7000..0x6000_8000).contains(&a) || (0x6001_4000..0x6001_5000).contains(&a) || (0x6009_1000..0x6009_2000).contains(&a)
            || matches!(a, 0x6009_6048 | 0x6009_604c | 0x6009_60a4 | 0x6009_60a8) {
            let p = &self.periph;
            self.pwm.deliver(self.cycles, &mut *self.board, |pin| p.pwm_output(pin));
        }
        // a SPI flash/PSRAM command completes before the guest reads its result
        if self.periph.spi_exec { self.run_spi(); }
        // a register list software started runs at once
        if a >> 12 == 0x60093 {
            if let Some((entry, to_mem, head)) = self.periph.pau.take_start(self.periph.lpsys.0.ram.read(0x478)) { let l = self.periph.pau.layout(); esp_periph::regdma::run(self, l, entry, to_mem, head); }
        }
        // a memory-to-memory channel copies as its second half starts
        if a >> 12 == 0x60080 && self.periph.gdma.inner.gdma.m2m_pending() { let mut g = std::mem::take(&mut self.periph.gdma.inner.gdma); g.m2m_step(self); self.periph.gdma.inner.gdma = g; }
        // a GP-SPI transfer reaches the board now, after the GPIO edges that preceded it (the
        // display's D/C line is a GPIO set right before each transaction)
        if self.periph.spi2.dma_tx_pending.is_some() { self.spi2_dma_tx(); }
        if self.periph.aes.dma_pending { self.aes_dma_step(); }
        if self.periph.sha.dma_pending { self.sha_dma_step(); }
        if self.periph.spi2.has_pending_transfer() || !self.periph.gpio.0.changes.is_empty() || !self.periph.rmt.rmt.done.is_empty() { self.deliver_board_events(); }
        self.irq_dirty = true;
    }

    /// GP-SPI2's MOSI data phase through the AHB DMA out-channel bound to it: walk the
    /// descriptor chain in SRAM or PSRAM, hand the bytes to the SPI model, complete the channel.
    fn spi2_dma_tx(&mut self) {
        let Some(bits) = self.periph.spi2.dma_tx_pending else { return };
        let want = (bits as usize).div_ceil(8);
        let Some(ch) = self.periph.gdma.inner.gdma.out_channel_for(GDMA_SPI2) else { return };   // not started yet: the round's end retries
        let mut c = self.periph.gdma.inner.gdma.out[ch];
        let data = c.pull(self, want, false);
        self.periph.gdma.inner.gdma.out[ch] = c;
        self.periph.spi2.complete_dma_tx(&data);
    }

    /// Where a byte the DMA engines read lives: SRAM, LP SRAM or a mapped page of the cache window.
    fn locate(&self, addr: u32) -> Option<(&[u8], usize)> {
        match addr {
            SRAM_LOW..=0x4085_FFFF => Some((&self.sram, (addr - SRAM_LOW) as usize)),
            LP_SRAM_LOW..=0x5000_3FFF => Some((&self.lp_sram, (addr - LP_SRAM_LOW) as usize)),
            CACHE_LOW..=0x43FF_FFFF => {
                let shift = self.page_shift();
                let entry = *self.mmu.get(((addr - CACHE_LOW) >> shift) as usize)?;
                if entry & MMU_VALID == 0 { return None; }
                let off = (((entry & 0x1ff) as usize) << shift) + (addr & ((1 << shift) - 1)) as usize;
                Some((if entry & MMU_PSRAM != 0 { &self.psram } else { &self.flash }, off))
            }
            _ => None,
        }
    }
    /// A word the DMA engines read (descriptors); 0 where nothing is mapped.
    pub(crate) fn peek32(&self, addr: u32) -> u32 {
        match self.locate(addr) { Some((b, o)) if o + 4 <= b.len() => u32::from_le_bytes(b[o..o + 4].try_into().unwrap()), _ => 0 }
    }
    pub(crate) fn peek_bytes(&self, addr: u32, n: usize) -> Option<Vec<u8>> {
        (0..n as u32).map(|i| self.locate(addr.wrapping_add(i)).and_then(|(b, o)| b.get(o).copied())).collect()
    }

    /// GPIO edges precede SPI transfers.
    fn deliver_board_events(&mut self) {
        if !self.periph.gpio.0.changes.is_empty() { self.deliver_gpio_output(); }
        if let Some(transfer) = self.periph.spi2.take_transfer() {
            let rx = if self.board.uses_spi_pins() {
                let pins = PINS.routes(&self.periph.gpio.0, &self.periph.io_mux.0).spi_pins(&self.periph.spi2, SPI2_SIGNALS, SIG_GPIO_OUT, SPI2_NATIVE);
                if self.periph.spi2.log { eprintln!("[spi2] {:.6} s pins sclk {:#x} mosi {:#x} miso {:?} cs {:#x}", self.cycles as f64 / crate::periph::CPU_HZ as f64, pins.sclk, pins.mosi, pins.miso, pins.cs); }
                let (pre, data) = transfer.tx.split_at(transfer.pre_len.min(transfer.tx.len()));
                let tx_bits = if transfer.mosi { transfer.data_bits.min(data.len() * 8) } else { 0 };
                self.board.spi_exchange(&esp_soc::board::SpiTransfer { host: 2, pins, pre, pre_bits: pre.len() * 8, dummy_bits: transfer.dummy_bits,
                                                                    tx: data, tx_bits, rx_bits: transfer.rx_len * 8, full_duplex: transfer.full_duplex, cs_keep: transfer.cs_keep })
            } else {
                self.board.spi_transfer(2, &transfer.tx, transfer.rx_len)
            };
            // in full duplex the host hears its own MOSI when the matrix takes MISO from that pad
            let looped = transfer.full_duplex && transfer.mosi && transfer.rx_len > 0 && self.periph.gpio.0.loops(57, 58);
            let rx = if looped { transfer.tx[transfer.pre_len.min(transfer.tx.len())..].to_vec() } else { rx };
            // DMA_RX_ENA: the received bytes also go through the AHB DMA in-channel bound to SPI2,
            // the descriptor closed with SUC_EOF when the transaction ends, as on the C6 and the S3
            if transfer.dma_rx && transfer.rx_len > 0 {
                if let Some(ch) = self.periph.gdma.inner.gdma.in_channel_for(GDMA_SPI2) {
                    let data: Vec<u8> = (0..transfer.rx_len).map(|i| rx.get(i).copied().unwrap_or(0xff)).collect();
                    self.scatter_in(ch, &data, data.len() as u32);
                    self.irq_dirty = true;
                }
            }
            self.periph.spi2.finish_transfer(transfer, &rx);
        }
        if !self.periph.rmt.rmt.done.is_empty() {
            for (ch, bits) in std::mem::take(&mut self.periph.rmt.rmt.done) {
                let pin = self.periph.gpio.0.pin_for_signal(RMT_SIG_OUT0 + ch as u32).unwrap_or(u8::MAX);
                self.board.rmt_frame(pin, &bits);
            }
            self.irq_dirty = true;
        }
    }

    /// The pads the GPIO matrix routes a GP-SPI2 chip select to (FSPICS0..5): they carry the
    /// controller's select, high (inactive) between its transactions, not GPIO_OUT.
    fn spi_cs_pads(&self) -> u64 {
        let g = &self.periph.gpio.0;
        g.func_out_sel.iter().enumerate().fold(0u64, |m, (pin, &sel)| if matches!(sel & 0x1ff, 61 | 101..=105) { m | 1 << pin } else { m }) & g.enable
    }

    fn deliver_gpio_output(&mut self) {
        let cs = self.spi_cs_pads();
        let g = &mut self.periph.gpio.0;
        let out = g.out | cs;
        for c in &mut g.changes { c.1 = out & (1u64 << c.0) != 0; }
        // a pad that became a chip select (or stopped being one) changes level as well
        let mut moved = (cs ^ self.reported_cs) & g.enable & !g.changes.iter().fold(0u64, |m, c| m | 1 << c.0);
        while moved != 0 { let pin = moved.trailing_zeros() as u8; g.changes.push((pin, out & (1u64 << pin) != 0)); moved &= moved - 1; }
        self.reported_cs = cs;
        if let Some(ev) = &mut self.gpio_events { for &(pin, level) in &g.changes { ev.push((self.cycles, pin, level)); } }
        if self.debug.has("gpio") { for &(pin, level) in &g.changes { eprintln!("[gpio] {:.6} s GPIO{pin} = {}", self.cycles as f64 / crate::periph::CPU_HZ as f64, level as u8); } }
        self.pwm.speaker.gpio(self.cycles, &g.changes);
        self.board.gpio_output_at(self.cycles, &g.changes, g.enable, out);
        g.changes.clear();
    }

    /// Execute a pending SPI1 command against the flash or PSRAM array.
    fn run_spi(&mut self) {
        self.periph.spi_exec = false;
        self.periph.spi1.0.missed = self.periph.sampling_missed();
        self.periph.spi1.0.execute(&mut self.flash, &mut self.psram);
        for (mem, off, len) in std::mem::take(&mut self.periph.spi1.0.dirty) {
            self.pages.written(if mem == esp_periph::spi_mem::DirtyMem::Flash { SRC_FLASH } else { SRC_PSRAM }, off, len);
        }
    }

    /// Write straight into flash (image loaders, not the guest).
    pub fn write_flash(&mut self, offset: usize, data: &[u8]) -> Result<(), String> {
        let target = self.flash.get_mut(offset..).and_then(|tail| tail.get_mut(..data.len())).ok_or("flash image too large")?;
        target.copy_from_slice(data);
        self.pages.written(SRC_FLASH, offset, data.len());
        Ok(())
    }

    /// The flash offset the cache window maps `addr` to (None for PSRAM or an invalid entry).
    pub(crate) fn flash_off(&self, addr: u32) -> Option<usize> {
        if !(CACHE_LOW..CACHE_HIGH).contains(&addr) { return None; }
        let shift = self.page_shift();
        let entry = *self.mmu.get(((addr - CACHE_LOW) >> shift) as usize)?;
        if entry & MMU_VALID == 0 || entry & MMU_PSRAM != 0 { return None; }
        let off = (((entry & 0x1ff) as usize) << shift) + (addr & ((1 << shift) - 1)) as usize;
        (off < self.flash.len()).then_some(off)
    }

    pub fn load_bytes(&mut self, addr: u32, data: &[u8]) -> Result<(), String> {
        // the mask ROM ELF links its .eh_frame at address 0 (the C6's into the cache window);
        // nothing reads it
        if (CACHE_LOW..CACHE_HIGH).contains(&addr) || addr < CLINT_BASE { return Ok(()); }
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

    fn devices(&mut self, cycles: u32) {
        if self.periph.spi_exec { self.run_spi(); }
        self.periph.tick(cycles as u64);
        self.i2s_step(cycles as u64);
        self.wifi_step();
        // a duty written earlier takes effect at the timer's overflow
        let p = &self.periph;
        self.pwm.deliver_if_latched(p.ledc.latched, self.cycles, &mut *self.board, |pin| p.pwm_output(pin));
        if self.board_edges { self.irq_dirty |= esp_soc::gpio::deliver_board_inputs(&mut *self.board, &mut self.periph.gpio.0, &mut self.gpio_events, self.cycles); }
        if self.periph.spi2.dma_tx_pending.is_some() { self.spi2_dma_tx(); }
        if self.periph.sdio.needs_service() { self.service_sdio(); }
        if self.periph.ble_sec.pending { let mut c = std::mem::take(&mut self.periph.ble_sec); c.run(self); self.periph.ble_sec = c; }
        if self.periph.ble.pending { self.ble_bb_step(); }
        if self.periph.aes.dma_pending { self.aes_dma_step(); }
        if self.periph.sha.dma_pending { self.sha_dma_step(); }
        self.deliver_board_events();
    }

    /// AES through its DMA channels (`esp_periph::Gdma::aes_step`), in the round that has both started.
    fn aes_dma_step(&mut self) {
        let (mut g, mut aes) = (std::mem::take(&mut self.periph.gdma.inner.gdma), std::mem::take(&mut self.periph.aes));
        self.irq_dirty |= g.aes_step(GDMA_AES, &mut aes, self);
        self.periph.gdma.inner.gdma = g;
        self.periph.aes = aes;
    }
    /// The same for the SHA accelerator (`esp_periph::Gdma::sha_step`).
    fn sha_dma_step(&mut self) {
        let (mut g, mut sha) = (std::mem::take(&mut self.periph.gdma.inner.gdma), std::mem::take(&mut self.periph.sha));
        self.irq_dirty |= g.sha_step(7, &mut sha, self);
        self.periph.gdma.inner.gdma = g;
        self.periph.sha = sha;
    }
}

impl SocBus {
    /// The SDIO slave's DMA, through memory as the SLC sees it.
    fn service_sdio(&mut self) {
        let mut s = std::mem::replace(&mut self.periph.sdio, esp_periph::sdio_slave::SdioSlave::new(esp_periph::sdio_slave::link()));
        if s.service(self) { self.irq_dirty = true; }
        self.periph.sdio = s;
    }
}

impl esp_periph::sdmmc::DmaMemory for SocBus {
    fn read(&mut self, addr: u32, buf: &mut [u8]) -> bool {
        for (i, b) in buf.iter_mut().enumerate() { match self.resolve(addr.wrapping_add(i as u32)) { Some((m, o, _)) => *b = m[o], None => return false } }
        true
    }
    fn write(&mut self, addr: u32, data: &[u8]) -> bool {
        for (i, &b) in data.iter().enumerate() { match self.resolve(addr.wrapping_add(i as u32)) { Some((m, o, true)) => m[o] = b, _ => { self.written_at(addr, i); return false } } }
        self.written_at(addr, data.len());
        true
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
    fn chain_allowed(&self) -> bool { !self.irq_dirty && !self.periph.lpsys.0.sw_reset }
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
    fn block_break(&self) -> bool { self.irq_dirty }
}

impl esp32c6::ble::NativeBus for SocBus {
    const CPU_HZ: u64 = crate::periph::CPU_HZ;
    const SRAM: std::ops::Range<u32> = SRAM_LOW..SRAM_HIGH;
    const FLASH: std::ops::Range<u32> = CACHE_LOW..CACHE_HIGH;
    fn native(&mut self) -> &mut esp32c6::ble::Ble { &mut self.ble }
    fn now_cycles(&self) -> u64 { self.cycles }
    fn flash_offset(&mut self, addr: u32) -> Option<usize> { self.flash_off(addr) }
    fn flash_image(&mut self) -> &mut [u8] { &mut self.flash }
    fn flash_changed(&mut self, off: usize, len: usize) { self.pages.written(SRC_FLASH, off, len) }
    fn load(&mut self, addr: u32, data: &[u8]) -> Result<(), String> { self.load_bytes(addr, data) }
    fn ble_debug(&self) -> bool { self.debug.has("ble") }
    fn native_and_air(&mut self) -> (&mut esp32c6::ble::Ble, &mut dyn world::ble::BleAir) { (&mut self.ble, &mut self.periph.wifi_mac.air) }
}

impl SocBus {
    /// The BLE baseband's scheduler, through memory and on the world's air.
    fn ble_bb_step(&mut self) {
        let mut b = std::mem::take(&mut self.periph.ble);
        b.log = self.debug.has("ble");
        b.service(self);
        self.periph.ble = b;
        esp_periph::Dispatch::refresh_optional(&mut self.periph, 0xa1);
        self.irq_dirty = true;
        self.air_host_step();
    }
    /// Carry the phone's GATT client to the world's central and back.
    pub fn air_host_step(&mut self) {
        let cycles = self.cycles;
        self.air_host.pump(&mut self.periph.wifi_mac.air, cycles / (crate::periph::CPU_HZ / 1_000_000));
        for line in self.air_host.drain_log() { eprintln!("[ble] t={:.6}s {line}", cycles as f64 / crate::periph::CPU_HZ as f64); }
    }
}

impl esp32c6::ble_bb::BbBus for SocBus {
    fn bb_read(&mut self, addr: u32, buf: &mut [u8]) -> bool { esp_periph::sdmmc::DmaMemory::read(self, addr, buf) }
    fn bb_write(&mut self, addr: u32, data: &[u8]) -> bool { esp_periph::sdmmc::DmaMemory::write(self, addr, data) }
    fn bb_air(&mut self) -> &mut dyn world::ble::BleAir { &mut self.periph.wifi_mac.air }
}
