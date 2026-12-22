//! ESP32-C6 memory map.
//!
//! One address space for instructions and data: the 320 KB mask ROM at `0x4000_0000`, 512 KB of
//! HP SRAM at `0x4080_0000`, 16 KB of LP SRAM at `0x5000_0000`, and a single 16 MB flash cache
//! window at `0x4200_0000` behind a 256-entry MMU. The MMU is programmed through two SPI0
//! registers (item index / item content), not a memory-mapped table as on the C3.

use crate::periph::{Peripherals, CPU_SUB_BASE, CPU_SUB_END, PERIPH_BASE, PERIPH_END};
use emu_core::bus::{FastMem, TlbEntry};
use emu_core::pagemap::PageMap;
use riscv_rv32::bus::{Bus, Fault};
use world::{Air, RxMeta, RxView, TxVector};

/// GPIO matrix output signal of RMT TX channel 0 (soc/gpio_sig_map.h); channel n is this + n.
pub const RMT_SIG_OUT0: u32 = 71;
pub const ROM_LOW: u32 = 0x4000_0000;
pub const ROM_HIGH: u32 = 0x4005_0000;
pub const SRAM_LOW: u32 = 0x4080_0000;
pub const SRAM_HIGH: u32 = 0x4088_0000;
pub const LP_SRAM_LOW: u32 = 0x5000_0000;
pub const LP_SRAM_HIGH: u32 = 0x5000_4000;
pub const FLASH_LOW: u32 = 0x4200_0000;
pub const FLASH_HIGH: u32 = 0x4300_0000;
pub const MMU_ENTRIES: usize = 256;
/// bit 9 marks an entry valid; bits 8:0 are the flash page
pub const MMU_VALID: u32 = 1 << 9;
/// SPI0 registers the MMU is driven through
pub const SPI_MMU_ITEM_CONTENT: u32 = 0x37c;
pub const SPI_MMU_ITEM_INDEX: u32 = 0x380;
pub const SPI_MMU_POWER_CTRL: u32 = 0x384;
/// The memories, as `PageMap` sources.
const SRC_SRAM: u32 = 0; const SRC_ROM: u32 = 1; const SRC_LP: u32 = 2; const SRC_FLASH: u32 = 3;

#[derive(emu_snap::Snap)]
pub struct SocBus {
    pub ble: crate::ble::Ble,
    /// the phone's GATT client (`ble connect|discover|read ...`) without `--ble`: the world's
    /// central connects to the chip's own controller on the air
    pub air_host: esp_soc::ble::peer::AirHost,
    pub rom: Vec<u8>,
    pub sram: Vec<u8>,
    pub lp_sram: Vec<u8>,
    pub flash: Vec<u8>,
    pub mmu: [u32; MMU_ENTRIES],
    pub mmu_index: u32,
    /// SPI_MEM_MMU_POWER_CTRL: bits 4:3 select the page size (0 = 64 KB, 1 = 32, 2 = 16, 3 = 8)
    pub mmu_power_ctrl: u32,
    pub periph: Peripherals,
    /// a bare module: nothing on the pins
    pub board: esp_soc::Board,
    uart_pins: bool,
    pub cycles: u64,
    pub last_fault: Option<(u32, bool)>,
    /// a peripheral write may have moved an interrupt line: re-derive before the next instruction
    pub irq_dirty: bool,
    /// A source may have changed since the lines were last derived (by a read or device time).
    pub lines_stale: bool,
    /// GPIO edges for observers, while one wants them: (cycle, pin, level)
    pub gpio_events: Option<Vec<(u64, u8, bool)>>,
    pub debug: esp_soc::DebugFlags,
    /// `--debug pcs`: instructions executed per 64-byte block of code, reported at the end
    pub pc_hist: Option<std::collections::HashMap<u32, u64>>,
    /// the PWM signal on each pin as the board last heard of it
    pub(crate) pwm: esp_soc::board::PwmPins,
    pub(crate) i2s_loop: esp_soc::audio::I2sLoop,
    board_edges: bool,
    /// The pads GP-SPI2 drives as chip selects that the board was last told are high
    reported_cs: u64,
    /// the software TLB and write versions of the memories (`emu_core::pagemap`): whatever changes
    /// `mmu`, `mmu_power_ctrl` or a buffer's size must call `mmu_changed` or `memory_resized`
    pages: PageMap,
    /// device time not delivered yet (`esp_soc::devtime`): delivered at the devices' next
    /// deadline (`device_budget`), at a register access, and at the round after one
    pub dtime: esp_soc::devtime::DeviceTime,
    /// what the cores' cycles take at the CPU clock firmware selected
    pub cpu_clock: esp_soc::cpu_clock::CpuClock,
}

impl SocBus {
    /// Attach controller devices and restore inputs driven by the persistent board.
    pub fn attach_board_devices(&mut self) {
        self.board.set_time_base(crate::periph::CPU_HZ);    // the board counts time in this bus's cycles
        self.uart_pins = self.board.uses_uart_pins();
        self.board_edges = self.board.uses_gpio_edges();
        self.pwm.speaker.attach(&*self.board);
        for (bus, address, device) in self.board.i2c_devices() {
            if bus == 0 { self.periph.i2c.attach(address, device); }
        }
        self.irq_dirty |= { let (up, down) = self.board.board_pulls(); self.periph.gpio.set_board_pulls(up, down) };
        for (pin, level) in self.board.input_levels() {
            self.irq_dirty |= self.periph.gpio.set_input(pin, level);
        }
        for pin in self.board.released_inputs() { esp_soc::SocBus::gpio_release_input(self, pin); }
    }

    pub fn new(flash_size: usize, mac: [u8; 6]) -> Self {
        SocBus {
            ble: Default::default(), air_host: Default::default(),
            rom: vec![0; (ROM_HIGH - ROM_LOW) as usize],
            sram: vec![0; (SRAM_HIGH - SRAM_LOW) as usize],
            lp_sram: vec![0; (LP_SRAM_HIGH - LP_SRAM_LOW) as usize],
            flash: vec![0xff; flash_size],
            mmu: [0; MMU_ENTRIES], mmu_index: 0, mmu_power_ctrl: 0,
            periph: Peripherals::new(mac), board: Box::new(esp_soc::NoBoard), uart_pins: false,
            cycles: 0, last_fault: None, irq_dirty: true, lines_stale: true, gpio_events: None, debug: Default::default(), pc_hist: None, pwm: esp_soc::board::PwmPins::new(31, crate::periph::CPU_HZ), board_edges: false, reported_cs: 0,
            pages: PageMap::new(&[0; 4]), dtime: Default::default(), cpu_clock: esp_soc::cpu_clock::CpuClock::new(crate::periph::CPU_HZ), i2s_loop: Default::default(),
        }.with_pages()
    }

    fn with_pages(mut self) -> Self { self.memory_resized(); self.refresh_cpu_clock(); self }
    /// A buffer was replaced: size the version table again.
    pub fn memory_resized(&mut self) {
        let sizes = [self.sram.len(), self.rom.len(), self.lp_sram.len(), self.flash.len()];
        self.pages.resize(&sizes);
    }
    /// The MMU maps the flash window differently.
    pub fn mmu_changed(&mut self) { self.pages.remapped(1 << SRC_FLASH); }
    /// Flash bytes changed behind the CPU's back (the BLE controller's code patch).
    pub(crate) fn flash_written(&mut self, off: usize, len: usize) { self.pages.written(SRC_FLASH, off, len); }

    #[inline(always)]
    fn buf(&self, src: u32) -> &[u8] {
        match src { SRC_SRAM => &self.sram, SRC_ROM => &self.rom, SRC_LP => &self.lp_sram, _ => &self.flash }
    }
    #[inline(always)]
    fn buf_mut(&mut self, src: u32) -> &mut Vec<u8> {
        match src { SRC_SRAM => &mut self.sram, SRC_ROM => &mut self.rom, SRC_LP => &mut self.lp_sram, _ => &mut self.flash }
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
            SRAM_LOW..=0x4087_FFFF => region(SRAM_LOW, SRAM_HIGH, SRC_SRAM, true),
            ROM_LOW..=0x4004_FFFF => region(ROM_LOW, ROM_HIGH, SRC_ROM, false),
            LP_SRAM_LOW..=0x5000_3FFF => region(LP_SRAM_LOW, LP_SRAM_HIGH, SRC_LP, true),
            FLASH_LOW..=0x42FF_FFFF => {
                let shift = self.page_shift();
                let entry = *self.mmu.get(((addr - FLASH_LOW) >> shift) as usize)?;
                if entry & MMU_VALID == 0 { return None; }
                let size = 1u32 << shift;
                let off = (entry & 0x1ff) << shift;
                // a page the flash ends inside is left to `resolve`
                if off as usize + size as usize > self.flash.len() { return None; }
                (addr & !(size - 1), (addr & !(size - 1)) + size, off, SRC_FLASH, false)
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

    /// log2 of the MMU page size
    #[inline]
    pub fn page_shift(&self) -> u32 { 16 - ((self.mmu_power_ctrl >> 3) & 3) }

    /// Resolve to (buffer, offset, writable). The flash window goes through the MMU.
    fn resolve(&mut self, addr: u32) -> Option<(&mut Vec<u8>, usize, bool)> {
        match addr {
            SRAM_LOW..=0x4087_FFFF => Some((&mut self.sram, (addr - SRAM_LOW) as usize, true)),
            ROM_LOW..=0x4004_FFFF => Some((&mut self.rom, (addr - ROM_LOW) as usize, false)),
            LP_SRAM_LOW..=0x5000_3FFF => Some((&mut self.lp_sram, (addr - LP_SRAM_LOW) as usize, true)),
            FLASH_LOW..=0x42FF_FFFF => {
                let shift = self.page_shift();
                let idx = ((addr - FLASH_LOW) >> shift) as usize;
                if idx >= MMU_ENTRIES { return None; }
                let entry = self.mmu[idx];
                if entry & MMU_VALID == 0 { return None; }
                let off = (((entry & 0x1ff) as usize) << shift) + (addr & ((1 << shift) - 1)) as usize;
                if off < self.flash.len() { Some((&mut self.flash, off, false)) } else { None }
            }
            _ => None,
        }
    }

    #[inline]
    fn is_periph(addr: u32) -> bool { (PERIPH_BASE..PERIPH_END).contains(&addr) || (CPU_SUB_BASE..CPU_SUB_END).contains(&addr) }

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
                if self.presented() == b && !esp_soc::SocBus::sw_reset(self) && !self.periph.radio.tx_started { self.irq_dirty = false; }
            }
        }
        self.dtime.touch();
    }
    /// A register of the PLIC's and INTPRI's enable, clear, priority and threshold registers (not the line types, not INTPRI's software interrupts, which are sources): its write changes no interrupt source and no routing.
    fn controller_only(addr: u32) -> bool {
        ((CPU_SUB_BASE..CPU_SUB_BASE + 0x400).contains(&addr) && matches!(addr & 0x3ff, 0x00 | 0x08 | 0x10..=0x90))
            || ((addr & !0xfff) == 0x600C_5000 && matches!(addr & 0xfff, 0x00 | 0x0c..=0x8c | 0xa8))
    }
    /// Derive the lines from the sources; they are current until a read or device time may have
    /// changed a source.
    pub(crate) fn refresh_lines(&mut self) { self.periph.refresh_lines(); self.lines_stale = false; }
    /// The interrupt each core is offered, as `Soc::irqs` reports it.
    pub(crate) fn presented(&self) -> [Option<u32>; 1] {
        [self.periph.intc.lines.pending()]
    }

    /// The CPU clock PCR selects (`clk_ll_cpu_get_*` in ESP-IDF's
    /// `hal/esp32c6/include/hal/clk_tree_ll.h`): SYSCLK_CONF.SOC_CLK_SEL 17:16 (the crystal, the 480 MHz
    /// PLL over 3, RC_FAST), CPU_FREQ_CONF's dividers for the PLL 15:8 and the others 7:0, and its
    /// CPU_HS_120M_FORCE bit 16.
    fn cpu_hz(&mut self) -> u64 {
        let (sysclk, freq) = (self.periph.read32(0x6009_6110), self.periph.read32(0x6009_6118));
        let (ls, hs) = ((freq & 0xff) as u64 + 1, (freq >> 8 & 0xff) as u64 + 1);
        match sysclk >> 16 & 3 { 0 => 40_000_000 / ls, 1 => if hs == 1 && freq & 1 << 16 != 0 { 120_000_000 } else { 160_000_000 / hs }, _ => esp_periph::timg::RC_FAST_HZ / ls }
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
    /// next round, for work that is retried at every round until it can go ahead and for devices
    /// whose time is not predicted (MCPWM, the board's UART pins).
    fn device_budget(&mut self) -> u64 {
        let board = if self.board_edges { self.board.next_deadline() } else { None };
        self.dtime.set_board(board);
        let p = &self.periph;
        if p.spi_exec || p.spi2.dma_tx_pending.is_some() || p.aes.dma_pending || p.sha.dma_pending || p.spi2.has_pending_transfer()
            || !p.gpio.changes.is_empty() || !p.gpio.input_changes.is_empty() || !p.wifi_mac.tx_pending.is_empty() || p.sdio.needs_service() || p.ble_sec.pending || p.ble_bb.pending
            || p.pmu.requested() || p.radio.rx_write.is_some() || p.radio.tx_request.is_some() || !p.rmt.rmt.done.is_empty() || self.uart_pins { return 0; }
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
        // IDF v5.5.4 components/soc/esp32c6/register/soc/gpio_reg.h: GPIO_IN/IN1.
        if self.board_edges && matches!(addr & !3, 0x6009_103c | 0x6009_1040) { self.irq_dirty |= esp_soc::gpio::deliver_board_inputs(&mut *self.board, &mut self.periph.gpio, &mut self.gpio_events, self.cycles); }
        let w = if (CPU_SUB_BASE..CPU_SUB_END).contains(&addr) {
            self.periph.cpu_sub_read(addr - CPU_SUB_BASE)
        } else if (addr & !0xfff) == PERIPH_BASE + 0x2000 && matches!(addr & 0xfff, SPI_MMU_ITEM_CONTENT | SPI_MMU_ITEM_INDEX | SPI_MMU_POWER_CTRL) {
            match addr & 0xfff {
                SPI_MMU_ITEM_CONTENT => self.mmu[(self.mmu_index as usize) & (MMU_ENTRIES - 1)],
                SPI_MMU_ITEM_INDEX => self.mmu_index,
                _ => self.mmu_power_ctrl,
            }
        } else {
            self.periph.read32(addr & !3)
        };
        esp_periph::mmio::subword_load(w, addr, size)
    }

    fn periph_write_now(&mut self, addr: u32, v: u32, size: u32) {
        let a = addr & !3;
        let merge = |old: u32| match size {
            4 => v,
            _ => esp_periph::mmio::subword_store(old, addr, v, size),
        };
        if (CPU_SUB_BASE..CPU_SUB_END).contains(&a) {
            let old = self.periph.cpu_sub_read(a - CPU_SUB_BASE);
            self.periph.cpu_sub_write(a - CPU_SUB_BASE, merge(old));
            self.irq_dirty = true;
            return;
        }
        if (a & !0xfff) == PERIPH_BASE + 0x2000 {
            match a & 0xfff {
                SPI_MMU_ITEM_CONTENT => {
                    let i = (self.mmu_index as usize) & (MMU_ENTRIES - 1);
                    let v = merge(self.mmu[i]) & 0x7ff;
                    if self.mmu[i] != v { self.mmu[i] = v; self.mmu_changed(); }
                    return;
                }
                SPI_MMU_ITEM_INDEX => { self.mmu_index = merge(self.mmu_index) & 0xff; return; }
                SPI_MMU_POWER_CTRL => { let v = merge(self.mmu_power_ctrl); if self.mmu_power_ctrl != v { self.mmu_power_ctrl = v; self.mmu_changed(); } return; }
                _ => {}
            }
        }
        let v = if size == 4 { v } else { merge(self.periph.read32(a)) };
        let old_drive = (self.periph.gpio.enable, self.periph.gpio.out);
        self.periph.write32(a, v);
        // PCR_SYSCLK_CONF, PCR_CPU_FREQ_CONF: the CPU clock
        if matches!(a, 0x6009_6110 | 0x6009_6118) { self.refresh_cpu_clock(); }
        if self.periph.sdio.needs_service() { self.service_sdio(); }
        if self.periph.ble_sec.pending { let mut c = std::mem::take(&mut self.periph.ble_sec); c.run(self); self.periph.ble_sec = c; }
        // LEDC, MCPWM, the GPIO matrix, the clock gates: what the pins' PWM signals are
        if matches!(a >> 12, 0x60007 | 0x60014 | 0x60091 | 0x60096) { self.deliver_pwm(); }
        // a matrix write may route a pad to a chip select or away from one
        if old_drive != (self.periph.gpio.enable, self.periph.gpio.out) || ((0x6009_1000..0x6009_2000).contains(&a) && self.spi_cs_pads() != self.reported_cs) {
            self.deliver_gpio_output();
        }
        if let Some(port) = match a { 0x60000000 => Some(0), 0x60001000 => Some(1), _ => None } {
            if self.uart_pins { self.board.uart_tx(self.cycles, self.periph.uart_route(port), v as u8); }
        }
        // A SPI flash command must complete before the guest reads its result (see the C3 notes:
        // running it at the quantum boundary loses the race and reads back zeros).
        if self.periph.spi_exec { self.run_spi(); }
        // TX_START: the radio's DMA reads the frame now, at the instruction that started it
        if self.periph.radio.tx_request.is_some() { self.radio_tx_fetch(); }
        // a register list software started runs at once
        if a >> 12 == 0x60093 {
            if let Some((entry, to_mem, head)) = self.periph.pau.take_start(0) { let l = self.periph.pau.layout(); esp_periph::regdma::run(self, l, entry, to_mem, head); }
        }
        // a memory-to-memory channel copies as its second half starts
        if a >> 12 == 0x60080 && self.periph.gdma.gdma.m2m_pending() { let mut g = std::mem::take(&mut self.periph.gdma.gdma); g.m2m_step(self); self.periph.gdma.gdma = g; }
        // A GP-SPI transfer reaches the board now, after the GPIO edges that preceded it: the
        // display's D/C line is a GPIO the driver sets right before each transaction.
        if self.periph.spi2.dma_tx_pending.is_some() { self.spi2_dma_tx(); }
        if self.periph.spi2.has_pending_transfer() || !self.periph.gpio.changes.is_empty() { self.deliver_board_events(); }
        self.irq_dirty = true;
    }

    /// A word of SRAM for the DMA engines (descriptors and buffers live there).
    pub(crate) fn sram32(&self, addr: u32) -> u32 {
        let o = addr.wrapping_sub(SRAM_LOW) as usize;
        if o.checked_add(4).is_some_and(|end| end <= self.sram.len()) { u32::from_le_bytes(self.sram[o..o + 4].try_into().unwrap()) } else { 0 }
    }

    /// The 802.15.4 TX DMA: `buf[0]` is the PSDU length including the 2-byte FCS the hardware
    /// appends, `buf[1..]` the MAC frame. A buffer outside SRAM or a length under 2 is a driver
    /// bug on real silicon too; here it is reported and the transmission carries no bytes.
    fn radio_tx_fetch(&mut self) {
        let Some(addr) = self.periph.radio.tx_request.take() else { return };
        let o = addr.wrapping_sub(SRAM_LOW) as usize;
        let psdu = match self.sram.get(o) {
            Some(&len) => {
                let mac = (len & 0x7f).saturating_sub(2) as usize;
                if o.checked_add(1 + mac).is_some_and(|end| end <= self.sram.len()) { self.sram[o + 1..o + 1 + mac].to_vec() } else { Vec::new() }
            }
            None => Vec::new(),
        };
        if psdu.is_empty() { eprintln!("[802.15.4] TX_START with an empty or unmapped frame at {:#010x}", addr); }
        self.periph.radio.tx_loaded(psdu);
    }

    /// The 802.15.4 RX DMA: the completed frame, RSSI and LQI go where `DMA_RX_ADDR` points.
    fn radio_rx_store(&mut self) {
        let Some((addr, buf)) = self.periph.radio.rx_write.take() else { return };
        let o = addr.wrapping_sub(SRAM_LOW) as usize;
        if o.checked_add(buf.len()).is_some_and(|end| end <= self.sram.len()) { self.sram[o..o + buf.len()].copy_from_slice(&buf); self.pages.written(SRC_SRAM, o, buf.len()); }
        else { eprintln!("[802.15.4] RX_DONE: DMA_RX_ADDR {:#010x} is not in SRAM, frame lost", addr); }
    }

    /// A frame from the medium (MAC header + payload, no FCS): started `Some(cycles)` ago (RX_DONE
    /// when its air time is up) or complete now (`None`; the buffer is written before the next
    /// instruction). Returns whether the radio took it; the interrupt lines are re-derived before
    /// the next instruction either way.
    pub fn radio_receive(&mut self, frame: &[u8], rssi: i8, lqi: u8, started_ago: Option<u64>) -> bool {
        let taken = self.periph.radio.receive(frame, rssi, lqi, started_ago);
        if self.periph.radio.rx_write.is_some() { self.radio_rx_store(); }
        self.irq_dirty = true;
        taken
    }

    /// GP-SPI2's MOSI data phase through the GDMA out-channel bound to it (trigger 0): walk the
    /// descriptor chain, hand the bytes to the SPI model, and complete the channel.
    /// Bytes of HP SRAM for the WiFi MAC's DMA, or nothing if the range is not all SRAM.
    pub(crate) fn sram_bytes(&self, addr: u32, len: usize) -> Option<&[u8]> {
        let o = addr.wrapping_sub(SRAM_LOW) as usize;
        o.checked_add(len).filter(|&end| end <= self.sram.len()).map(|end| &self.sram[o..end])
    }
    pub(crate) fn sram_store(&mut self, addr: u32, data: &[u8]) -> bool {
        let o = addr.wrapping_sub(SRAM_LOW) as usize;
        match o.checked_add(data.len()).filter(|&end| end <= self.sram.len()) {
            Some(end) => { self.sram[o..end].copy_from_slice(data); self.pages.written(SRC_SRAM, o, data.len()); true }
            None => false,
        }
    }
    fn now_us(&self) -> u64 { self.cycles / (crate::periph::CPU_HZ / 1_000_000) }

    /// WiFi transmit: the frames the library queued come out of their descriptors (word 0 bits
    /// 27:14 the packet's length, word 1 the packet), complete at once, and go to the access point; what
    /// it passes on as data goes to the network behind it.
    fn wifi_tx_step(&mut self) {
        let now_us = self.now_us();
        for (queue, low) in std::mem::take(&mut self.periph.wifi_mac.tx_pending) {
            let desc = self.periph.wifi_mac.addr(low);
            let (dw0, pkt) = (self.sram32(desc), self.sram32(desc.wrapping_add(4)));
            // The packet is an 8-byte hardware header (word 0 bits 13:0 the frame's length) and the frame.
            const TX_HEADER: usize = 8;
            let packet = self.sram_bytes(pkt, ((dw0 >> 14) & 0x3fff) as usize).unwrap_or_default();
            let len = packet.get(..4).map_or(0, |w| ((u32::from_le_bytes(w.try_into().unwrap()) & 0x3fff) as usize).saturating_sub(4));   // the FCS, which the MAC writes, is counted
            let frame = packet.get(TX_HEADER..TX_HEADER + len).unwrap_or_default().to_vec();
            if frame.is_empty() && !packet.is_empty() { eprintln!("[wifi] TX queue {}: a {}-byte packet whose header says {} bytes of frame; not sent", queue, packet.len(), len); }
            if self.periph.wifi_mac.log || self.debug.has("wifi-frames") { eprintln!("[wifi] TX queue {} desc {:#010x} {}", queue, desc, world::wifi::describe(&frame)); }
            // the rate the library chose: the queue's PLCP1 word (`mac_tx_set_plcp1`, 0x600A_5488 - 116 × queue)
            let plcp1 = self.periph.misc.generic.get(&0xa5).map_or(0, |b| b.read(0x488 - 116 * queue as u32));
            let phy = esp_soc::rx_ctrl::tx_phy(plcp1, esp_soc::rx_ctrl::RateCodes::He);
            let mac = &mut self.periph.wifi_mac;
            let out = mac.air.station_tx(&frame, TxVector { phy }, now_us);
            // the queue completes when its exchange is over
            mac.tx_completing.push((out.done_at_us, queue, out));
        }
    }

    /// Complete the transmissions whose exchange (contention, airtime, SIFS, ACK) is over.
    fn wifi_tx_complete(&mut self) {
        let now_us = self.now_us();
        let mut i = 0;
        while i < self.periph.wifi_mac.tx_completing.len() {
            if self.periph.wifi_mac.tx_completing[i].0 > now_us { i += 1; continue; }
            let (_, q, out) = self.periph.wifi_mac.tx_completing.remove(i);
            // the result word `hal_mac_get_txq_complete` (libpp hal_mac_tx.o) reads at
            // 0x600A54E8 - 116 * queue, in a block no device here claims: bits 15:12 the status that
            // `lmacProcessTxComplete` dispatches on (0 success, 5 ACK timeout, as on the ESP32),
            // bits 23:16 the ACK's SNR (`world::TxOutcome::result_word`)
            let r = 0x4e8 - 116 * q as u32;
            let block = self.periph.misc.generic.entry(0xa5).or_default();
            let w = block.read(r) & !(0x1ff << 16 | 0xf << 12);
            block.write(r, w | out.result_word());
            self.periph.wifi_mac.tx_done(q);
            self.irq_dirty = true;
        }
    }

    /// The virtual air: what the access point has due (beacons, responses) and what the network
    /// sends the station, one frame at a time into the RX ring, paced as on the other chips
    /// (`world::wifi::Station`).
    fn wifi_air_step(&mut self) {
        let now_us = self.now_us();
        if self.periph.wifi_mac.air.next_event_us().is_none_or(|t| now_us < t) { return; }
        // one frame in flight: the ring counts as full until software has recycled the
        // descriptor filled last (`Station::next_rx`)
        let busy = { let d = self.periph.wifi_mac.rx_filled_desc; d != 0 && self.sram32(d) & world::wifi::RX_DESC_HAS_DATA != 0 };
        let rx = RxView { free_descriptors: u32::from(!busy), free_bytes: 0, paced: true };
        let Some(ppdu) = self.periph.wifi_mac.air.rx_due(now_us, &rx) else { return };
        let mut accepted = 0u64;
        for (i, frame) in ppdu.mpdus.iter().enumerate() {
            if self.wifi_rx_deliver(frame, &ppdu.meta) { accepted |= 1 << i; }
        }
        self.periph.wifi_mac.air.rx_result(ppdu.id, accepted, now_us);
    }

    /// One received frame into the next RX descriptor, behind the control header this MAC puts in
    /// front. The layout is the one `wDev_ProcessRxSucData` reads, which is not the public
    /// `esp_wifi_rxctrl_t`: 84 fixed bytes (byte 0 the RSSI, byte 3 bits 4 and 5 the address
    /// match, byte 8 the end state, bytes 12..15 the timestamp, bytes 33..34 bits 9:0 the length
    /// of a channel-estimate dump), that dump, then 8 bytes with the frame length (14 bits, FCS
    /// included) and the receive state, then the frame and its FCS. No channel estimate is
    /// produced, so the header is 92 bytes. The library writes the channel into byte 21 itself.
    fn wifi_rx_deliver(&mut self, frame: &[u8], meta: &RxMeta) -> bool {
        const RX_CTRL: usize = 92;
        let mac = &self.periph.wifi_mac;
        if mac.rx_next == 0 { return false; }
        let desc = mac.addr(mac.rx_next);
        let log = mac.air.logs_frames();
        let (dw0, buf, next) = (self.sram32(desc), self.sram32(desc.wrapping_add(4)), self.sram32(desc.wrapping_add(8)));
        let total = RX_CTRL + frame.len() + 4;
        // hardware-owned, empty, and big enough (size is the low 14 bits)
        if dw0 & (1 << 31) == 0 || dw0 & (1 << 30) != 0 || ((dw0 & 0x3fff) as usize) < total { return false; }
        let group = frame.len() >= 5 && frame[4] & 1 == 1;
        let mut words = [0u32; RX_CTRL / 4];
        // MAC version 2's `esp_wifi_rxctrl_t` (ESP-IDF v5.5 `esp_wifi_he_types.h`): the RSSI, the
        // timestamp, the noise floor with the primary channel (bits 11:8), the PPDU format
        // (`cur_bb_format`, word 9 bits 27:24)
        words[0] = meta.rssi_dbm as u8 as u32 | 1 << 28 | if group { 0 } else { 1 << 29 };   // RSSI; match 0, and match 1 for our own address
        words[3] = meta.timestamp_us as u32;                            // timestamp
        words[5] = meta.noise_dbm as u8 as u32 | (meta.channel as u32 & 0xf) << 8 | (meta.secondary as u32 & 0xf) << 12;
        words[9] = esp_soc::rx_ctrl::bb_format(meta.phy) << 24;
        words[21] = (frame.len() as u32 + 4) & 0x3fff;                  // byte 84: the frame's length with its FCS
        words[22] = 0;                                                  // byte 88: receive state, 0 = good
        let mut b: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        b.extend_from_slice(frame);
        b.extend_from_slice(&world::wifi::fcs(frame).to_le_bytes());
        if !self.sram_store(buf, &b) { return false; }
        let filled = (dw0 & !(0x3fff << 14)) | (total as u32) << 14 | 1 << 30;           // length, has_data; size and owner stay
        self.sram_store(desc, &filled.to_le_bytes());
        self.periph.wifi_mac.rx_filled(desc, next);
        if log { eprintln!("[wifi] RX -> desc {:#010x} (was {:#010x}, next {:#010x}) buf {:#010x} {}", desc, dw0, next, buf, world::wifi::describe(frame)); }
        self.irq_dirty = true;
        true
    }

    fn spi2_dma_tx(&mut self) {
        let Some(bits) = self.periph.spi2.dma_tx_pending else { return };
        let want = (bits as usize).div_ceil(8);
        let Some(ch) = self.periph.gdma.gdma.out_channel_for(0) else { return };   // not started yet: the round's end retries
        let mut c = self.periph.gdma.gdma.out[ch];
        let data = c.pull(self, want, false);
        self.periph.gdma.gdma.out[ch] = c;
        self.periph.spi2.complete_dma_tx(&data);
    }

    /// AES through its DMA channels (`esp_periph::Gdma::aes_step`), in the round that has both started.
    fn aes_dma_step(&mut self) {
        let (mut g, mut aes) = (std::mem::take(&mut self.periph.gdma.gdma), std::mem::take(&mut self.periph.aes));
        self.irq_dirty |= g.aes_step(6, &mut aes, self);
        self.periph.gdma.gdma = g;
        self.periph.aes = aes;
    }
    /// The same for the SHA accelerator (`esp_periph::Gdma::sha_step`).
    fn sha_dma_step(&mut self) {
        let (mut g, mut sha) = (std::mem::take(&mut self.periph.gdma.gdma), std::mem::take(&mut self.periph.sha));
        self.irq_dirty |= g.sha_step(7, &mut sha, self);
        self.periph.gdma.gdma = g;
        self.periph.sha = sha;
    }

    /// The pads the GPIO matrix routes a GP-SPI2 chip select to (FSPICS0..5, IDF v5.5.4
    /// components/soc/esp32c6/include/soc/gpio_sig_map.h: 68, 101..105): they carry the
    /// controller's select, high (inactive) between its transactions, not GPIO_OUT.
    fn spi_cs_pads(&self) -> u64 {
        let g = &self.periph.gpio;
        g.func_out_sel.iter().enumerate().fold(0u64, |m, (pin, &sel)| if matches!(sel & 0xff, 68 | 101..=105) { m | 1 << pin } else { m }) & g.enable
    }

    fn deliver_gpio_output(&mut self) {
        let cs = self.spi_cs_pads();
        let g = &mut self.periph.gpio;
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

    /// GPIO edges precede SPI transfers and completed RMT frames.
    fn deliver_board_events(&mut self) {
        if !self.periph.gpio.changes.is_empty() { self.deliver_gpio_output(); }
        if let Some(transfer) = self.periph.spi2.take_transfer() {
            let rx = if self.board.uses_spi_pins() {
                // IDF v5.5.4 components/soc/esp32c6/include/soc/gpio_sig_map.h:115-126,197-209;
                // register/soc/io_mux_reg.h:182-209,243-272 gives native function 2 and pins.
                let pins = esp_soc::pins::ChipPins::C6.routes(&self.periph.gpio, &self.periph.io_mux)
                    .spi_pins(&self.periph.spi2, [63, 64, 65, 68, 101, 102, 103, 104, 105], 128, &[(2, 6, 7, 2, &[16, 17, 18, 19, 20, 21])]);
                // the transaction phase by phase, as the C5 and the S3 hand it over: a pin-aware
                // board (board-kit's) takes it through `spi_exchange`, whose default flattens it
                // into `spi_transfer_pins`
                let (pre, data) = transfer.tx.split_at(transfer.pre_len.min(transfer.tx.len()));
                let tx_bits = if transfer.mosi { transfer.data_bits.min(data.len() * 8) } else { 0 };
                self.board.spi_exchange(&esp_soc::board::SpiTransfer { host: 2, pins, pre, pre_bits: pre.len() * 8, dummy_bits: transfer.dummy_bits,
                                                                    tx: data, tx_bits, rx_bits: transfer.rx_len * 8, full_duplex: transfer.full_duplex, cs_keep: transfer.cs_keep })
            } else {
                self.board.spi_transfer(2, &transfer.tx, transfer.rx_len)
            };
            // in full duplex the host hears its own MOSI when the matrix takes MISO from that pad
            let looped = transfer.full_duplex && transfer.mosi && transfer.rx_len > 0 && self.periph.gpio.loops(64, 65);
            let rx = if looped { transfer.tx[transfer.pre_len.min(transfer.tx.len())..].to_vec() } else { rx };
            // DMA_RX_ENA: the received bytes also go through the GDMA in-channel bound to SPI2
            // (peripheral 0), the descriptor closed with SUC_EOF when the transaction ends, as on
            // the S3 (`soc/esp32s3/src/bus/dma.rs`)
            if transfer.dma_rx && transfer.rx_len > 0 {
                if let Some(ch) = self.periph.gdma.gdma.in_channel_for(0) {
                    let data: Vec<u8> = (0..transfer.rx_len).map(|i| rx.get(i).copied().unwrap_or(0xff)).collect();
                    self.scatter_in(ch, &data, data.len() as u32);
                    self.irq_dirty = true;
                }
            }
            self.periph.spi2.finish_transfer(transfer, &rx);
        }
        if !self.periph.rmt.rmt.done.is_empty() { for (ch, bits) in std::mem::take(&mut self.periph.rmt.rmt.done) { let pin = self.periph.gpio.pin_for_signal(RMT_SIG_OUT0 + ch as u32).unwrap_or(u8::MAX); self.board.rmt_frame(pin, &bits); } self.irq_dirty = true; }
    }

    /// Execute a pending SPI1 command against the flash image.
    fn run_spi(&mut self) {
        self.periph.spi_exec = false;
        let mut no_psram = Vec::new();
        self.periph.spi1.0.execute(&mut self.flash, &mut no_psram);
        for (mem, off, len) in std::mem::take(&mut self.periph.spi1.0.dirty) {
            if mem == esp_periph::spi_mem::DirtyMem::Flash { self.pages.written(SRC_FLASH, off, len); }
        }
    }

    /// Write straight into flash (image loaders, not the guest).
    pub fn write_flash(&mut self, offset: usize, data: &[u8]) -> Result<(), String> {
        let target = self.flash.get_mut(offset..).and_then(|tail| tail.get_mut(..data.len()))
            .ok_or("flash image too large")?;
        target.copy_from_slice(data);
        self.pages.written(SRC_FLASH, offset, data.len());
        Ok(())
    }

    pub(crate) fn flash_off(&mut self, addr: u32) -> Option<usize> {
        if !(FLASH_LOW..FLASH_HIGH).contains(&addr) { return None; }
        self.resolve(addr).map(|(_, off, _)| off)
    }

    pub fn load_bytes(&mut self, addr: u32, data: &[u8]) -> Result<(), String> {
        // The mask ROM ELF links its .eh_frame at the flash window; nothing ever reads it.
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

    /// Run the SPI1 controller if the guest just kicked it, advance device time, deliver what
    /// the devices produced to the board.
    /// Tell the board which pins carry which PWM signal, where that changed.
    pub(crate) fn deliver_pwm(&mut self) {
        let p = &self.periph;
        self.pwm.deliver(self.cycles, &mut *self.board, |pin| p.ledc.output(&p.gpio, pin).or_else(|| p.mcpwm.output(&p.gpio, pin)));
    }

    fn devices(&mut self, cycles: u32) {
        if self.periph.spi_exec { self.run_spi(); }
        self.periph.tick(cycles as u64);
        self.i2s_step(cycles as u64);
        // a duty written earlier takes effect at the timer's overflow
        let p = &self.periph;
        self.pwm.deliver_if_latched(p.ledc.latched, self.cycles, &mut *self.board, |pin| p.ledc.output(&p.gpio, pin).or_else(|| p.mcpwm.output(&p.gpio, pin)));
        if self.board_edges { self.irq_dirty |= esp_soc::gpio::deliver_board_inputs(&mut *self.board, &mut self.periph.gpio, &mut self.gpio_events, self.cycles); }
        if self.uart_pins {
            for input in self.board.uart_rx(self.cycles) {
                self.periph.uart_pin_input(&input);
                self.irq_dirty = true;
            }
        }
        if self.periph.radio.rx_write.is_some() { self.radio_rx_store(); }
        if self.periph.spi2.dma_tx_pending.is_some() { self.spi2_dma_tx(); }
        if self.periph.aes.dma_pending { self.aes_dma_step(); }
        if self.periph.sha.dma_pending { self.sha_dma_step(); }
        if !self.periph.wifi_mac.tx_pending.is_empty() { self.wifi_tx_step(); }
        if !self.periph.wifi_mac.tx_completing.is_empty() { self.wifi_tx_complete(); }
        if self.periph.wifi_mac.air.has_ap() { self.wifi_air_step(); let now_us = self.now_us(); self.periph.wifi_mac.air.advance_to(now_us); }
        if self.periph.sdio.needs_service() { self.service_sdio(); }
        if self.periph.ble_sec.pending { let mut c = std::mem::take(&mut self.periph.ble_sec); c.run(self); self.periph.ble_sec = c; }
        if self.periph.ble_bb.pending { self.ble_bb_step(); }
        self.deliver_board_events();
    }
}

impl SocBus {
    /// The BLE baseband's scheduler, through memory and on the world's air.
    fn ble_bb_step(&mut self) {
        let mut b = std::mem::take(&mut self.periph.ble_bb);
        b.log = self.debug.has("ble");
        b.service(self);
        self.periph.ble_bb = b;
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

impl crate::ble_bb::BbBus for SocBus {
    fn bb_read(&mut self, addr: u32, buf: &mut [u8]) -> bool { esp_periph::sdmmc::DmaMemory::read(self, addr, buf) }
    fn bb_write(&mut self, addr: u32, data: &[u8]) -> bool { esp_periph::sdmmc::DmaMemory::write(self, addr, data) }
    fn bb_air(&mut self) -> &mut dyn world::ble::BleAir { &mut self.periph.wifi_mac.air }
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
    /// a peripheral write may have moved a line: the core's run stops so the machine re-derives it
    #[inline(always)]
    fn block_break(&self) -> bool { self.irq_dirty }
}
