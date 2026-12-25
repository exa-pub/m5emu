//! ESP32-C3 memory map.
//!
//! Simpler than the S3's: one core, no PSRAM, an 8 MB cache window per bus and a flat 128-entry
//! MMU. SRAM1 is dual-mapped (IRAM `0x4038_0000` and DRAM `0x3FC8_0000` are the same bytes);
//! SRAM0 below it is the instruction cache's, reachable only from the instruction bus.

mod pins;

use crate::periph::{Peripherals, PERIPH_BASE, PERIPH_END};
use emu_core::bus::{FastMem, TlbEntry};
use emu_core::pagemap::PageMap;
use riscv_rv32::bus::{Bus, Fault};
use world::{Air, RxMeta, RxView, TxVector};

pub const SRAM_SIZE: usize = 400 * 1024;
pub const IRAM_LOW: u32 = 0x4037_C000;
pub const IRAM_HIGH: u32 = 0x403E_0000;
pub const DRAM_LOW: u32 = 0x3FC8_0000;
pub const DRAM_HIGH: u32 = 0x3FCE_0000;
/// SRAM1 starts 16 KiB into the buffer: SRAM0 in front of it is instruction-bus only.
pub const DRAM_IN_SRAM: usize = 0x4000;
pub const IROM_MASK_LOW: u32 = 0x4000_0000;
pub const IROM_MASK_HIGH: u32 = 0x4006_0000;
pub const DROM_MASK_LOW: u32 = 0x3FF0_0000;
pub const DROM_MASK_HIGH: u32 = 0x3FF2_0000;
pub const RTC_SLOW_LOW: u32 = 0x5000_0000;
pub const RTC_SLOW_HIGH: u32 = 0x5000_2000;
pub const DBUS_LOW: u32 = 0x3C00_0000;
pub const DBUS_HIGH: u32 = 0x3C80_0000;
pub const IBUS_LOW: u32 = 0x4200_0000;
pub const IBUS_HIGH: u32 = 0x4280_0000;
pub const MMU_TABLE: u32 = 0x600C_5000;
pub const MMU_ENTRIES: usize = 128;
/// bit 8 marks an entry invalid; bits 7:0 are the 64 KiB flash page
pub const MMU_INVALID: u32 = 1 << 8;
pub const PAGE: u32 = 0x1_0000;
/// The memories, as `PageMap` sources.
const SRC_SRAM: u32 = 0; const SRC_IROM: u32 = 1; const SRC_DROM: u32 = 2; const SRC_RTC: u32 = 3; const SRC_FLASH: u32 = 4;

#[derive(emu_snap::Snap)]
pub struct SocBus {
    pub ble: esp_soc::ble::vhci::Ble,
    pub sram: Vec<u8>,
    pub irom: Vec<u8>,
    pub drom: Vec<u8>,
    pub rtc_slow: Vec<u8>,
    pub flash: Vec<u8>,
    pub mmu: [u32; MMU_ENTRIES],
    pub periph: Peripherals,
    /// a bare module: nothing on the pins
    pub board: esp_soc::Board,
    uart_pins: bool,
    pub(crate) board_edges: bool,
    pub(crate) pins_active: bool,
    pub cycles: u64,
    pub last_fault: Option<(u32, bool)>,
    /// a peripheral write may have moved an interrupt line: re-derive before the next instruction
    pub irq_dirty: bool,
    /// A source may have changed since the lines were last derived (by a read or device time).
    pub lines_stale: bool,
    /// GPIO edges for observers, while one wants them: (cycle, pin, level)
    pub gpio_events: Option<Vec<(u64, u8, bool)>>,
    pub debug: esp_soc::DebugFlags,
    /// the PWM signal on each pin as the board last heard of it
    pub(crate) pwm: esp_soc::board::PwmPins,
    pub(crate) i2s_loop: esp_soc::audio::I2sLoop,
    /// the software TLB and write versions of the memories (`emu_core::pagemap`): whatever changes
    /// `mmu` or a buffer's size must call `mmu_changed` or `memory_resized`
    pages: PageMap,
    /// device time not delivered yet (`esp_soc::devtime`): delivered at the devices' next
    /// deadline (`device_budget`), at a register access, and at the round after one
    pub dtime: esp_soc::devtime::DeviceTime,
    /// what the cores' cycles take at the CPU clock firmware selected
    pub cpu_clock: esp_soc::cpu_clock::CpuClock,
}

impl esp_soc::rx_ring::RxMemory for SocBus {
    fn rx_word(&mut self, addr: u32) -> u32 { self.sram32(addr) }
    fn rx_store(&mut self, addr: u32, data: &[u8]) -> bool { self.sram_store(addr, data) }
}

impl SocBus {
    pub fn new(flash_size: usize, mac: [u8; 6]) -> Self {
        SocBus {
            ble: Default::default(),
            sram: vec![0; SRAM_SIZE],
            irom: vec![0; (IROM_MASK_HIGH - IROM_MASK_LOW) as usize],
            drom: vec![0; (DROM_MASK_HIGH - DROM_MASK_LOW) as usize],
            rtc_slow: vec![0; (RTC_SLOW_HIGH - RTC_SLOW_LOW) as usize],
            flash: vec![0xff; flash_size],
            mmu: [MMU_INVALID; MMU_ENTRIES],
            periph: Peripherals::new(mac), board: Box::new(esp_soc::NoBoard), uart_pins: false, board_edges: false, pins_active: false,
            cycles: 0, last_fault: None, irq_dirty: true, lines_stale: true, gpio_events: None, debug: Default::default(), pwm: esp_soc::board::PwmPins::new(22, crate::periph::CPU_HZ),
            pages: PageMap::new(&[0; 5]), dtime: Default::default(), cpu_clock: esp_soc::cpu_clock::CpuClock::new(crate::periph::CPU_HZ), i2s_loop: Default::default(),
        }.with_pages()
    }

    fn with_pages(mut self) -> Self { self.memory_resized(); self.refresh_cpu_clock(); self }
    /// A buffer was replaced: size the version table again.
    pub fn memory_resized(&mut self) {
        let sizes = [self.sram.len(), self.irom.len(), self.drom.len(), self.rtc_slow.len(), self.flash.len()];
        self.pages.resize(&sizes);
    }
    /// The MMU maps the cache windows differently.
    pub fn mmu_changed(&mut self) { self.pages.remapped(1 << SRC_FLASH); }
    /// Flash bytes changed behind the CPU's back (the BLE trampoline restored at a reboot).
    pub(crate) fn flash_written(&mut self, off: usize, len: usize) { self.pages.written(SRC_FLASH, off, len); }

    #[inline(always)]
    fn buf(&self, src: u32) -> &[u8] {
        match src { SRC_SRAM => &self.sram, SRC_IROM => &self.irom, SRC_DROM => &self.drom, SRC_RTC => &self.rtc_slow, _ => &self.flash }
    }
    #[inline(always)]
    fn buf_mut(&mut self, src: u32) -> &mut Vec<u8> {
        match src { SRC_SRAM => &mut self.sram, SRC_IROM => &mut self.irom, SRC_DROM => &mut self.drom, SRC_RTC => &mut self.rtc_slow, _ => &mut self.flash }
    }
    /// The mapping of `addr` from the TLB, filled from the memory map (as `resolve` reads it) on a miss.
    #[inline(always)]
    fn lookup(&mut self, addr: u32) -> Option<TlbEntry> {
        match self.pages.get(addr) { Some(e) => Some(e), None => self.tlb_fill(addr) }
    }
    #[inline(never)]
    fn tlb_fill(&mut self, addr: u32) -> Option<TlbEntry> {
        let page = addr & !0xffff;
        // a fixed region [lo, hi) of `src` from offset `base`, clipped to this 64 KiB page
        let region = |lo: u32, hi: u32, src: u32, base: u32, w: bool| { let a = page.max(lo); (a, (page + 0x1_0000).min(hi), a - lo + base, src, w) };
        let (lo, hi, off, src, w) = match addr {
            DRAM_LOW..=0x3FCD_FFFF => region(DRAM_LOW, DRAM_HIGH, SRC_SRAM, DRAM_IN_SRAM as u32, true),
            IRAM_LOW..=0x403D_FFFF => region(IRAM_LOW, IRAM_HIGH, SRC_SRAM, 0, true),
            IROM_MASK_LOW..=0x4005_FFFF => region(IROM_MASK_LOW, IROM_MASK_HIGH, SRC_IROM, 0, false),
            DROM_MASK_LOW..=0x3FF1_FFFF => region(DROM_MASK_LOW, DROM_MASK_HIGH, SRC_DROM, 0, false),
            RTC_SLOW_LOW..=0x5000_1FFF => region(RTC_SLOW_LOW, RTC_SLOW_HIGH, SRC_RTC, 0, true),
            DBUS_LOW..=0x3C7F_FFFF | IBUS_LOW..=0x427F_FFFF => {
                let entry = self.mmu[((addr & 0x7F_FFFF) >> 16) as usize];
                if entry & MMU_INVALID != 0 { return None; }
                let off = (entry & 0xff) * PAGE;
                // a page the flash ends inside is left to `resolve`
                if off as usize + PAGE as usize > self.flash.len() { return None; }
                (page, page + PAGE, off, SRC_FLASH, false)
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

    /// Resolve to (buffer, offset, writable). Cache windows go through the MMU.
    fn resolve(&mut self, addr: u32) -> Option<(&mut Vec<u8>, usize, bool)> {
        match addr {
            DRAM_LOW..=0x3FCD_FFFF => Some((&mut self.sram, (addr - DRAM_LOW) as usize + DRAM_IN_SRAM, true)),
            IRAM_LOW..=0x403D_FFFF => Some((&mut self.sram, (addr - IRAM_LOW) as usize, true)),
            IROM_MASK_LOW..=0x4005_FFFF => Some((&mut self.irom, (addr - IROM_MASK_LOW) as usize, false)),
            DROM_MASK_LOW..=0x3FF1_FFFF => Some((&mut self.drom, (addr - DROM_MASK_LOW) as usize, false)),
            RTC_SLOW_LOW..=0x5000_1FFF => Some((&mut self.rtc_slow, (addr - RTC_SLOW_LOW) as usize, true)),
            DBUS_LOW..=0x3C7F_FFFF | IBUS_LOW..=0x427F_FFFF => {
                // both buses index one flat table; software keeps their page ranges disjoint
                let entry = self.mmu[((addr & 0x7F_FFFF) >> 16) as usize];
                if entry & MMU_INVALID != 0 { return None; }
                let off = (entry & 0xff) as usize * PAGE as usize + (addr & 0xffff) as usize;
                if off < self.flash.len() { Some((&mut self.flash, off, false)) } else { None }
            }
            _ => None,
        }
    }

    #[inline]
    fn is_periph(addr: u32) -> bool { (PERIPH_BASE..PERIPH_END).contains(&addr) }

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
    /// A register of INTERRUPT's enable, clear, priority and threshold registers (not the map, not the line types): its write changes no interrupt source and no routing.
    fn controller_only(addr: u32) -> bool {
        (addr & !0xfff) == 0x600C_2000 && matches!(addr & 0xfff, 0x104 | 0x10c | 0x114..=0x194)
    }
    /// Derive the lines from the sources; they are current until a read or device time may have
    /// changed a source.
    pub(crate) fn refresh_lines(&mut self) { self.periph.refresh_lines(); self.lines_stale = false; }
    /// The interrupt each core is offered, as `Soc::irqs` reports it.
    pub(crate) fn presented(&self) -> [Option<u32>; 1] {
        [self.periph.intc.lines.pending()]
    }

    /// The CPU clock SYSTEM selects (`clk_ll_cpu_get_src`, `clk_ll_cpu_get_freq_mhz_from_pll` in
    /// ESP-IDF's `hal/esp32c3/include/hal/clk_tree_ll.h`): SYSCLK_CONF.SOC_CLK_SEL 11:10 (the
    /// crystal, the PLL, RC_FAST) and PRE_DIV_CNT 9:0, CPU_PER_CONF.CPUPERIOD_SEL 1:0.
    fn cpu_hz(&mut self) -> u64 {
        let (sysclk, per) = (self.periph.read32(0x600c_0058), self.periph.read32(0x600c_0008));
        let div = (sysclk & 0x3ff) as u64 + 1;
        match sysclk >> 10 & 3 { 0 => 40_000_000 / div, 1 => if per & 3 == 0 { 80_000_000 } else { 160_000_000 }, _ => esp_periph::timg::RC_FAST_HZ / div }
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
        while c > 0 {
            let k = c.min(u32::MAX as u64) as u32;
            if self.pins_active { self.tick_with_pins(k); } else { self.devices(k); }
            c -= k as u64;
        }
        true
    }
    /// The host changed something the devices see: deliver their time first, and the next round.
    pub fn host_edit(&mut self) { self.deliver_devices(); self.dtime.touch(); }

    /// CPU cycles from now until a device could do something without a register access: change
    /// an interrupt line, memory or what the board sees. Early is fine, late is not; 0 is the
    /// next round, for work that is retried at every round and for what is not predicted (the
    /// BLE link controller's service, a transmitting RMT, the board's UART pins).
    fn device_budget(&mut self) -> u64 {
        let board = if self.board_edges { self.board.next_deadline() } else { None };
        self.dtime.set_board(board);
        let p = &self.periph;
        if p.spi_exec || p.aes.dma_pending || p.sha.dma_pending || !p.wifi.tx_pending.is_empty() || p.ble_lc.enabled() || self.uart_pins
            || p.rmt.rmt.is_running() || !p.rmt.rmt.done.is_empty() || !p.gpio.changes.is_empty() || p.spi2.has_pending_transfer() { return 0; }
        const APB: u64 = emu_core::clock::divider(&crate::periph::Peripherals::CLOCKS, emu_core::ClockDomain::Apb);
        const SLOW: u64 = emu_core::clock::divider(&crate::periph::Peripherals::CLOCKS, emu_core::ClockDomain::RtcSlow);
        let per_us = crate::periph::CPU_HZ / 1_000_000;
        let now = self.cycles;
        let until_us = |us: u64| (us * per_us).saturating_sub(now);
        let timer = p.cycles_until_timer();
        self.dtime.set_timer(timer);
        let mut b = timer as u64;
        for c in [p.usb.cycles_until_sof(), p.i2s.cycles_until_tx_frame(), p.i2s.cycles_until_rx_frame(),
                  p.ledc.apb_ticks_until_event().map(|t| t.saturating_sub(1) * APB),
                  p.rtc.slow_ticks_until_wdt().map(|t| t.saturating_sub(1) * SLOW),
                  p.wifi.tx_completing.iter().map(|e| until_us(e.0)).min(),
                  p.wifi.air.has_ap().then(|| world::Air::next_event_us(&p.wifi.air).map(until_us)).flatten(),
                  board.map(|t| t.saturating_sub(now))].into_iter().flatten() {
            b = b.min(c);
        }
        b
    }

    fn periph_read_now(&mut self, addr: u32, size: u32) -> u32 {
        // IDF v5.5.4 components/soc/esp32c3/register/soc/gpio_reg.h: GPIO_IN/IN1.
        if self.board_edges && matches!(addr & !3, 0x6000_403c | 0x6000_4040) { self.irq_dirty |= esp_soc::gpio::deliver_board_inputs(&mut *self.board, &mut self.periph.gpio, &mut self.gpio_events, self.cycles); }
        if (MMU_TABLE..MMU_TABLE + (MMU_ENTRIES as u32) * 4).contains(&addr) {
            return self.mmu[((addr - MMU_TABLE) >> 2) as usize];
        }
        let w = self.periph.read32(addr & !3);
        esp_periph::mmio::subword_load(w, addr, size)
    }

    fn periph_write_now(&mut self, addr: u32, v: u32, size: u32) {
        if (MMU_TABLE..MMU_TABLE + (MMU_ENTRIES as u32) * 4).contains(&addr) {
            let slot = &mut self.mmu[((addr - MMU_TABLE) >> 2) as usize];
            if *slot != v & 0x1ff { *slot = v & 0x1ff; self.mmu_changed(); }
            return;
        }
        let a = addr & !3;
        let v = match size {
            4 => v,
            _ => esp_periph::mmio::subword_store(self.periph.read32(a), addr, v, size),
        };
        let drive = (self.periph.gpio.enable, self.periph.gpio.out);
        self.periph.write32(a, v);
        // SYSTEM_RTC_FASTMEM_CONFIG.RTC_MEM_CRC_START (bit 8): deep sleep's checksum of the RTC memory
        // (LEN + 1 words, 30:20, from ADDR, 19:9), into RTC_FASTMEM_CRC. The ROM only compares two of
        // them, so the polynomial is a guess.
        if a == 0x600c_0048 && v & 1 << 8 != 0 {
            let (from, len) = ((v >> 9 & 0x7ff) as usize * 4, ((v >> 20 & 0x7ff) as usize + 1) * 4);
            let crc = self.rtc_slow.iter().cycle().skip(from).take(len).fold(u32::MAX, |mut c, &b| { c ^= b as u32; for _ in 0..8 { c = c >> 1 ^ if c & 1 != 0 { 0xedb8_8320 } else { 0 }; } c });
            self.periph.system.ram.write(0x48, v | 1 << 31);
            self.periph.system.ram.write(0x4c, crc);
        }
        // SYSTEM_CPU_PER_CONF, SYSTEM_SYSCLK_CONF: the CPU clock
        if matches!(a, 0x600c_0008 | 0x600c_0058) { self.refresh_cpu_clock(); }
        // LEDC, MCPWM, the GPIO matrix, the clock gates: what the pins' PWM signals are
        if matches!(a >> 12, 0x60019 | 0x60004 | 0x600c0) { self.deliver_pwm(); }
        if a & !0xfff == 0x6001_6000 { self.pins_active = self.board_edges || self.uart_pins || self.periph.rmt.rmt.is_running(); }
        if drive != (self.periph.gpio.enable, self.periph.gpio.out) {
            self.deliver_gpio_output();
        }
        if let Some(port) = match a { 0x60000000 => Some(0), 0x60010000 => Some(1), _ => None } {
            if self.uart_pins { self.board.uart_tx(self.cycles, self.periph.uart_route(port), v as u8); }
        }
        // A SPI flash command must complete before the guest can read its result: firmware kicks
        // the command and polls/reads the data registers a few instructions later, well inside one
        // scheduling quantum. Running it at the quantum boundary instead loses the race and the
        // read returns zeros — which is exactly how `E memspi: no response` showed up on a
        // non-power-on boot while a power-on boot happened to survive it.
        if self.periph.spi_exec { self.run_spi(); }
        // a memory-to-memory channel copies as its second half starts
        if a >> 12 == 0x6003f && self.periph.gdma.state.m2m_pending() { let mut g = std::mem::take(&mut self.periph.gdma.state); g.m2m_step(self); self.periph.gdma.state = g; }
        if a == 0x6002_4000 && self.periph.spi2.has_pending_transfer() { self.deliver_spi2_transfer(); }
        self.irq_dirty = true;
    }

    /// Attach controller 0 devices and reconnect board inputs after a reset.
    pub fn attach_board_devices(&mut self) {
        self.board.set_time_base(crate::periph::CPU_HZ);    // the board counts time in this bus's cycles
        self.uart_pins = self.board.uses_uart_pins();
        self.board_edges = self.board.uses_gpio_edges();
        self.pwm.speaker.attach(&*self.board);
        self.pins_active = self.board_edges || self.uart_pins || self.periph.rmt.rmt.is_running();
        for (bus, address, device) in self.board.i2c_devices() {
            if bus == 0 { self.periph.i2c.attach(address, device); }
        }
        self.irq_dirty |= { let (up, down) = self.board.board_pulls(); self.periph.gpio.set_board_pulls(up, down) | self.periph.gpio.set_board_wires(self.board.board_wires()) };
        for (pin, level) in self.board.input_levels() { self.periph.gpio.set_input(pin, level); }
        self.periph.gpio.input_changes.clear();
        self.irq_dirty = true;
        for pin in self.board.released_inputs() { esp_soc::SocBus::gpio_release_input(self, pin); }
    }

    fn deliver_gpio_output(&mut self) {
        let changes = &self.periph.gpio.changes;
        if let Some(events) = &mut self.gpio_events {
            events.extend(changes.iter().map(|&(pin, level)| (self.cycles, pin, level)));
        }
        self.pwm.speaker.gpio(self.cycles, changes);
        self.board.gpio_output_at(self.cycles, changes, self.periph.gpio.enable, self.periph.gpio.out);
        self.periph.gpio.changes.clear();
    }

    /// The MOSI data of an SPI2 transfer that comes through GDMA (USER.DMA_TX_ENA; peripheral 0,
    /// `SOC_GDMA_TRIG_PERIPH_SPI2`): the bytes of the bound out chain from where it stands, each
    /// finished descriptor handed back to the CPU with OUT_DONE, OUT_EOF on an EOF descriptor and
    /// OUT_TOTAL_EOF at the end of the chain, as the S3's DMA pump does. A transfer without a
    /// running channel completes with no data, as the S3's does when its source is missing.
    fn spi2_dma_tx(&mut self) {
        let Some(bits) = self.periph.spi2.dma_tx_pending else { return };
        let Some(ch) = self.periph.gdma.state.out_channel_for(0) else { self.periph.spi2.fail_dma_tx(); return };
        let mut c = self.periph.gdma.state.out[ch];
        let data = c.pull(self, (bits as usize).div_ceil(8), false);
        self.periph.gdma.state.out[ch] = c;
        self.periph.spi2.complete_dma_tx(&data);
    }

    fn deliver_spi2_transfer(&mut self) {
        if self.periph.spi2.dma_tx_pending.is_some() { self.spi2_dma_tx(); }
        let Some(transfer) = self.periph.spi2.take_transfer() else { return };
        // the transaction phase by phase, as the S3 hands it over: a pin-aware board (board-kit's)
        // takes it through `spi_exchange`, whose default flattens it into `spi_transfer_pins`
        let rx = if self.board.uses_spi_pins() {
            let (pins, pre) = (self.periph.spi2_pins(), transfer.pre_len.min(transfer.tx.len()));
            self.board.spi_exchange(&esp_soc::board::SpiTransfer {
                host: 2, pins, pre: &transfer.tx[..pre], pre_bits: pre * 8, dummy_bits: transfer.dummy_bits,
                tx: &transfer.tx[pre..], tx_bits: if transfer.mosi { transfer.data_bits.min((transfer.tx.len() - pre) * 8) } else { 0 },
                rx_bits: if transfer.rx_len > 0 { transfer.data_bits } else { 0 }, full_duplex: transfer.full_duplex, cs_keep: transfer.cs_keep,
            })
        } else {
            self.board.spi_transfer(2, &transfer.tx, transfer.rx_len)
        };
        // in full duplex the host hears its own MOSI when the matrix takes MISO from that pad
        let looped = transfer.full_duplex && transfer.mosi && transfer.rx_len > 0 && self.periph.gpio.loops(64, 65);
        let rx = if looped { transfer.tx[transfer.pre_len.min(transfer.tx.len())..].to_vec() } else { rx };
        // DMA_RX_ENA: the received bytes go into the GDMA's list (peripheral 0)
        if transfer.dma_rx && transfer.rx_len > 0 {
            let mut g = std::mem::take(&mut self.periph.gdma.state);
            g.receive(0, &rx, transfer.rx_len, self);
            self.periph.gdma.state = g;
        }
        self.periph.spi2.finish_transfer(transfer, &rx);
        self.irq_dirty = true;
    }

    #[inline(never)]
    fn receive_uart_input(&mut self) {
        for input in self.board.uart_rx(self.cycles) {
            self.periph.uart_pin_input(&input);
            self.irq_dirty = true;
        }
    }

    /// Execute a pending SPI1 command against the flash image.
    fn run_spi(&mut self) {
        self.periph.spi_exec = false;
        let mut no_psram = Vec::new();
        self.periph.spi1.execute(&mut self.flash, &mut no_psram);
        for (mem, off, len) in std::mem::take(&mut self.periph.spi1.dirty) {
            if mem == esp_periph::spi_mem::DirtyMem::Flash { self.pages.written(SRC_FLASH, off, len); }
        }
        self.periph.refresh_work();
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
        if !(IBUS_LOW..IBUS_HIGH).contains(&addr) && !(DBUS_LOW..DBUS_HIGH).contains(&addr) { return None; }
        self.resolve(addr).map(|(_, off, _)| off)
    }

    pub(crate) fn sram_bytes(&self, addr: u32, len: usize) -> Option<&[u8]> {
        let offset = addr.checked_sub(DRAM_LOW)? as usize + DRAM_IN_SRAM;
        self.sram.get(offset..offset.checked_add(len)?)
    }
    pub(crate) fn sram32(&self, addr: u32) -> u32 {
        self.sram_bytes(addr, 4).map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap()))
    }
    pub(crate) fn sram_store(&mut self, addr: u32, data: &[u8]) -> bool {
        let Some(offset) = addr.checked_sub(DRAM_LOW).map(|a| a as usize + DRAM_IN_SRAM) else { return false; };
        let Some(end) = offset.checked_add(data.len()) else { return false; };
        let Some(dst) = self.sram.get_mut(offset..end) else { return false; };
        dst.copy_from_slice(data);
        self.pages.written(SRC_SRAM, offset, data.len());
        true
    }

    /// AES through its DMA channels (`esp_periph::Gdma::aes_step`), in the round that has both started.
    fn aes_dma_step(&mut self) {
        let (mut g, mut aes) = (std::mem::take(&mut self.periph.gdma.state), std::mem::take(&mut self.periph.aes));
        self.irq_dirty |= g.aes_step(6, &mut aes, self);
        self.periph.gdma.state = g;
        self.periph.aes = aes;
    }
    /// The same for the SHA accelerator (`esp_periph::Gdma::sha_step`).
    fn sha_dma_step(&mut self) {
        let (mut g, mut sha) = (std::mem::take(&mut self.periph.gdma.state), std::mem::take(&mut self.periph.sha));
        self.irq_dirty |= g.sha_step(7, &mut sha, self);
        self.periph.gdma.state = g;
        self.periph.sha = sha;
    }

    fn now_us(&self) -> u64 { self.cycles / (crate::periph::CPU_HZ / 1_000_000) }

    /// WiFi MAC transmit: fetch the queued frames from their DMA descriptors and complete them.
    fn wifi_tx_step(&mut self) {
        let pending = std::mem::take(&mut self.periph.wifi.tx_pending);
        for (slot, desc) in pending {
            let dw0 = self.sram32(desc); let pkt = self.sram32(desc.wrapping_add(4));
            // the length counts the FCS, as the slot's PLCP LENGTH does (its field reads the same): the
            // MAC writes it, memory holds whatever was there
            let len = (((dw0 >> 12) & 0xfff) as usize).saturating_sub(4);
            let frame = self.sram_bytes(pkt, len).unwrap_or_default().to_vec();
            if self.periph.wifi.log || self.debug.has("wifi-frames") { eprintln!("[wifi] TX slot {} desc {:#010x} pkt {:#010x} {}", slot, desc, pkt, world::wifi::describe(&frame)); }
            let now_us = self.now_us();
            // the rate the library chose: the slot's PLCP1 word, where the S3's is (`mac_tx_set_plcp1`
            // of the C3's libpp, ESP-IDF v5.5, writes 0x6003_42F8 - 76 × slot as the S3's does)
            // (a queue past the eleventh has no PLCP1 word in this block: the link's rate)
            let phy = 0x2f8u32.checked_sub(76 * slot as u32).and_then(|o| esp_soc::rx_ctrl::tx_phy(self.periph.wifi.ram2.read(o), esp_soc::rx_ctrl::RateCodes::Ht));
            let out = self.periph.wifi.air.station_tx(&frame, TxVector { phy }, now_us);
            // the slot completes when its exchange is over
            self.periph.wifi.tx_completing.push((out.done_at_us, slot, out));
        }
    }

    /// Complete the transmissions whose exchange (contention, airtime, SIFS, ACK) is over.
    fn wifi_tx_complete(&mut self) {
        let now_us = self.now_us();
        let w = &mut self.periph.wifi;
        let mut i = 0;
        while i < w.tx_completing.len() {
            if w.tx_completing[i].0 <= now_us { let (_, q, out) = w.tx_completing.remove(i); w.tx_done(q, out.result_word()); self.irq_dirty = true; } else { i += 1; }
        }
    }

    /// The virtual air: beacons/responses from the AP and frames from the network backend land in the RX ring.
    fn wifi_air_step(&mut self) {
        let now_us = self.now_us();
        if self.periph.wifi.air.next_event_us().is_none_or(|t| now_us < t) { return; }
        // one frame in flight: the ring counts as full until software has recycled the
        // descriptor filled last (`Station::next_rx`)
        let busy = { let d = self.periph.wifi.rx_filled_desc; d != 0 && self.sram32(d) & world::wifi::RX_DESC_HAS_DATA != 0 };
        let rx = RxView { free_descriptors: u32::from(!busy), free_bytes: 0, paced: true };
        let Some(ppdu) = self.periph.wifi.air.rx_due(now_us, &rx) else { return };
        let mut accepted = 0u64;
        for (i, frame) in ppdu.mpdus.iter().enumerate() {
            if self.wifi_rx_deliver(frame, &ppdu.meta) { accepted |= 1 << i; }
        }
        self.periph.wifi.air.rx_result(ppdu.id, accepted, now_us);
    }

    /// One received frame into the RX ring (`esp_soc::rx_ring`), behind its `rx_ctrl` header, and the RX event.
    fn wifi_rx_deliver(&mut self, frame: &[u8], meta: &RxMeta) -> bool {
        let (chan, log) = (meta.channel as u32, self.periph.wifi.air.logs_frames());
        let bcast = frame.len() >= 5 && frame[4] & 1 == 1;
        // filter-match nibble: bit 28 is the "accepted by the address filter" bit the blob's RX path
        // requires in the C3 blob; inherited from the S3 model, not measured on C3 silicon.
        let fm = if bcast { 1u32 << 28 } else { (1u32 << 28) | (1u32 << 29) };
        // signed RSSI in dBm in the low byte, the rate and HT fields as `wifi_pkt_rx_ctrl_t`
        let (phy0, w1) = esp_soc::rx_ctrl::phy_words(meta.phy, meta.ampdu);
        let w0: u32 = fm | phy0 | (meta.rssi_dbm as u8 as u32);
        let w2: u32 = (meta.ampdu.map_or(0, |(n, _)| n as u32) << 8) | (chan << 16) | (chan << 20);   // ampdu_cnt, channel, secondary
        let w5: u32 = meta.noise_dbm as u8 as u32;                                         // noise floor (signed dBm)
        let w11: u32 = (frame.len() + 4) as u32 & 0xfff;                    // sig_len (incl. FCS), rx_state OK
        let header: Vec<u8> = [w0, w1, w2, meta.timestamp_us as u32, 0, w5, 0, 0, 0, 0, 0, w11].iter().flat_map(|w| w.to_le_bytes()).collect();
        let list = esp_soc::rx_ring::RxList { base: esp_periph::DMA_ADDR_BASE, length_bits: 12 };
        let first = self.periph.wifi.rx_next;
        let Some(esp_soc::rx_ring::Filled { last: desc, next }) = list.store(self, first, &header, esp_soc::rx_ring::stored_mpdu(frame, true)) else { return false };
        let w = &mut self.periph.wifi;
        w.rx_last = (desc & 0xf_ffff) | (1 << 24); w.rx_next = next & 0xf_ffff; w.rx_filled_desc = desc; w.events |= (1 << 14) | (1 << 24);   // RX data (wDev_ProcessFiq tests 0x1004000)   // registers hold masked descriptor addrs; rx_last uses the S3-derived 0x01 prefix
        if log { let d = world::wifi::describe(frame); if d.contains("auth")||d.contains("assoc") { eprintln!("[wifi] RX AUTH/ASSOC -> desc {:#010x} {}", desc, d); } else { eprintln!("[wifi] RX -> desc {:#010x} {}", desc, d); } }
        self.irq_dirty = true;
        true
    }

    pub fn load_bytes(&mut self, addr: u32, data: &[u8]) -> Result<(), String> {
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

    #[inline(always)]
    /// Tell the board which pins carry which PWM signal, where that changed.
    pub(crate) fn deliver_pwm(&mut self) {
        let p = &self.periph;
        self.pwm.deliver(self.cycles, &mut *self.board, |pin| p.ledc.output(&p.gpio, pin));
    }

    fn devices(&mut self, cycles: u32) {
        if self.periph.work_pending { self.pending_work(); }
        self.periph.tick(cycles as u64);
        self.i2s_step(cycles as u64);
        // a duty written earlier takes effect at the timer's overflow
        let p = &self.periph;
        self.pwm.deliver_if_latched(p.ledc.latched, self.cycles, &mut *self.board, |pin| p.ledc.output(&p.gpio, pin));
    }

    #[inline(never)]
    fn pending_work(&mut self) {
        if self.periph.ble_lc.enabled() {
            let asserted = esp_periph::Device::irq_sources(&self.periph.ble_lc);
            self.periph.ble_lc.service(&mut self.sram, &mut self.periph.wifi.air);
            self.irq_dirty |= esp_periph::Device::irq_sources(&self.periph.ble_lc) != asserted;
            // what the link controller may have written: its exchange memory
            let regions: Vec<_> = self.periph.ble_lc.em_regions(self.sram.len()).collect();
            for (at, len) in regions { self.pages.written(SRC_SRAM, at, len); }
            esp_periph::Dispatch::refresh_optional(&mut self.periph, 0x31);
            let cycles = esp_soc::SocBus::cycles(self);
            self.ble.air_host_step(&mut self.periph.wifi.air, cycles, crate::periph::CPU_HZ);
        }
        if self.periph.spi_exec { self.run_spi(); }
        if self.periph.aes.dma_pending { self.aes_dma_step(); }
        if self.periph.sha.dma_pending { self.sha_dma_step(); }
        if !self.periph.wifi.tx_pending.is_empty() { self.wifi_tx_step(); }
        if !self.periph.wifi.tx_completing.is_empty() { self.wifi_tx_complete(); }
        if self.periph.wifi.air.has_ap() { self.wifi_air_step(); let now_us = self.now_us(); self.periph.wifi.air.advance_to(now_us); }
        self.periph.refresh_work();
    }

    #[inline(never)]
    fn tick_with_pins(&mut self, cycles: u32) -> u32 {
        self.devices(cycles);
        if self.periph.rmt.rmt.is_running() { self.periph.rmt.rmt.tick(cycles as u64); }
        for (ch, bits) in std::mem::take(&mut self.periph.rmt.rmt.done) {
            let pin = self.periph.gpio.pin_for_signal(51 + ch as u32).unwrap_or(u8::MAX);
            self.board.rmt_frame(pin, &bits);
            self.irq_dirty = true;
        }
        self.pins_active = self.board_edges || self.uart_pins || self.periph.rmt.rmt.is_running();
        if self.board_edges {
            self.irq_dirty |= esp_soc::gpio::deliver_board_inputs(&mut *self.board, &mut self.periph.gpio, &mut self.gpio_events, self.cycles);
        }
        if self.uart_pins { self.receive_uart_input(); }
        1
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
    fn note_pc(&mut self, pc: u32) { self.periph.misc.cur_pc = pc; }
    /// a peripheral write may have moved a line: the core's run stops so the machine re-derives it
    #[inline(always)]
    fn block_break(&self) -> bool { self.irq_dirty }
}

/// SRAM as the GDMA reads and writes it (descriptors and buffers live there).
impl esp_periph::DmaMemory for SocBus {
    fn read(&mut self, addr: u32, buf: &mut [u8]) -> bool {
        match self.sram_bytes(addr, buf.len()) { Some(b) => { buf.copy_from_slice(b); true } None => false }
    }
    fn write(&mut self, addr: u32, data: &[u8]) -> bool { self.sram_store(addr, data) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pin_clock_participation_stops_when_rmt_finishes() {
        let mut bus = SocBus::new(4 << 20, [0; 6]);
        assert!(!bus.pins_active);
        assert_eq!(bus.tick(64), 1);
        bus.write32(0x6001_6010, 1 | 1 << 8 | 1 << 16).unwrap();
        assert!(bus.pins_active);
        assert!(esp_soc::SocBus::next_deadline(&bus).is_some_and(|n| n <= 31));
        assert_eq!(bus.tick(64), 1);
        assert!(!bus.pins_active);
        assert!(bus.periph.rmt.rmt.done.is_empty());
        // nothing is due any more: device time waits for a deadline or an access (`devtime`)
        assert_eq!(bus.tick(64), u32::from(!bus.dtime.lazy()));
        bus.read32(0x6001_6010).unwrap();
        assert_eq!(bus.dtime.pending(), 0, "an access delivers what was collected");
    /// TX_STOP in a high level with IDLE_OUT_EN: the output goes to its idle level then, not with
    /// the next transmission, whose receiver would take it for the first edge.
    #[test]
    fn a_stopped_rmt_output_goes_idle_at_once() {
        let mut bus = SocBus::new(4 << 20, [0; 6]);
        bus.write32(0x6001_6400, 0x7fff | 1 << 15 | 0x7fff << 16 | 1 << 31).unwrap();
        let conf = 1 << 6 | 1 << 8 | 1 << 16 | 1 << 3;
        bus.write32(0x6001_6010, conf | 1).unwrap();
        bus.tick(64);
        let level = |bus: &SocBus| esp_periph::fabric::PadDevice::level(&bus.periph.rmt.rmt, 0);
        assert!(level(&bus));
        bus.write32(0x6001_6010, conf | 1 << 7).unwrap();
        bus.tick(64);
        bus.read32(0x6001_6010).unwrap();
        assert!(!level(&bus));
    }

    }

    /// esp-idf's i2s_ll_tx_update / i2s_ll_rx_update set TX_CONF/RX_CONF.UPDATE (bit 8) and spin
    /// until the hardware clears it: the C3's I2S (0x6002D000) must clear it.
    #[test]
    fn i2s_update_bits_clear_themselves() {
        let mut bus = SocBus::new(4 << 20, [0; 6]);
        bus.write32(0x6002_d024, 1 << 8).unwrap();
        assert_eq!(bus.read32(0x6002_d024).unwrap() & (1 << 8), 0);
        bus.write32(0x6002_d020, 1 << 8).unwrap();
        assert_eq!(bus.read32(0x6002_d020).unwrap() & (1 << 8), 0);
    }

    /// esp_lcd's SPI panel IO on the C3 sends the pixel data with USER.DMA_TX_ENA through GDMA
    /// out channel 0 bound to SPI2 (peripheral 0) and polls DMA_INT_RAW.TRANS_DONE: the transfer
    /// takes the chain's bytes, hands the descriptor back and finishes.
    #[test]
    fn spi2_dma_transfer_takes_the_out_chain_and_finishes() {
        let mut bus = SocBus::new(4 << 20, [0; 6]);
        let (desc, buf) = (0x3fc9_0000u32, 0x3fc9_0010u32);
        bus.write32(desc, 1 << 31 | 1 << 30 | 4 << 12 | 4).unwrap();    // owner DMA, EOF, length 4, size 4
        bus.write32(desc + 4, buf).unwrap();
        bus.write32(desc + 8, 0).unwrap();
        bus.write32(buf, 0x4433_2211).unwrap();
        bus.write32(0x6003_f100, 0).unwrap();                            // OUT_PERI_SEL_CH0: SPI2
        bus.write32(0x6003_f0d0, 1 << 2).unwrap();                       // OUT_CONF0_CH0: OUT_AUTO_WRBACK
        bus.write32(0x6003_f0e0, 1 << 21 | (desc & 0xf_ffff)).unwrap();  // OUT_LINK_CH0: START
        bus.write32(0x6002_4010, 1 << 27).unwrap();                      // USER: MOSI data phase
        bus.write32(0x6002_401c, 31).unwrap();                           // MS_DLEN: 32 bits
        bus.write32(0x6002_4030, 1 << 28).unwrap();                      // DMA_CONF: DMA_TX_ENA
        bus.write32(0x6002_4000, 1 << 24).unwrap();                      // CMD: USR
        assert_ne!(bus.read32(0x6002_403c).unwrap() & (1 << 12), 0, "TRANS_DONE");
        assert_eq!(bus.read32(desc).unwrap() >> 31, 0, "the descriptor is the CPU's again");
        let g = &bus.periph.gdma.state.out[0];
        assert!(!g.running);
        assert_eq!(g.int_raw & 0b1011, 0b1011, "OUT_DONE, OUT_EOF, OUT_TOTAL_EOF");
    }

    /// GP-SPI2's TRANS_DONE set by software in DMA_INT_RAW (`spi_ll_set_int_stat`, how ESP-IDF's driver starts its
    /// first transaction) reaches the core once its line is enabled.
    #[test]
    fn spi2_interrupts_the_core() {
        let mut bus = SocBus::new(4096, [0; 6]);
        bus.write32(0x600c_204c, 4).unwrap();                    // SPI_INTR_2 -> line 4
        bus.write32(0x600c_2114 + 4 * 4, 1).unwrap();            // its priority
        bus.write32(0x6002_4034, 1 << 12).unwrap();
        bus.write32(0x6002_403c, 1 << 12).unwrap();
        assert_eq!(bus.periph.spi2.int_raw, 1 << 12);
        bus.write32(0x600c_2104, 1 << 4).unwrap();               // enable
        esp_soc::SocBus::refresh_irq(&mut bus);
        assert_eq!(bus.periph.source_status()[0], 1 << 19);
        assert_eq!(bus.presented()[0], Some(4));
        bus.write32(0x6002_403c, 0).unwrap();                    // `spi_ll_clear_int_stat`
        esp_soc::SocBus::refresh_irq(&mut bus);
        assert_eq!(bus.presented()[0], None);
    }
}
