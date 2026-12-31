//! ESP32-S3 memory map: internal SRAM (512 KiB, IRAM/DRAM aliases), mask ROM, RTC
//! memories, external flash + PSRAM through the 512-entry cache MMU, peripherals.
use crate::periph::{Peripherals, PERIPH_BASE, PERIPH_END};
use crate::board::Board;
mod dma;
pub use dma::{DmaDescriptorFault, DmaDescriptorWord};
use dma::Spi2DmaCompletion;
#[cfg(test)]
use dma::SPI2_DMA_DESCRIPTOR_STEP_BUDGET;
use xtensa_lx7::bus::{Bus, Fault};
use world::{Air, RxMeta, RxView, TxVector};

pub const SRAM_SIZE: usize = 512 * 1024;
pub const IRAM_LOW: u32 = 0x4037_0000;
pub const IRAM_HIGH: u32 = 0x403E_0000;
pub const DRAM_LOW: u32 = 0x3FC8_8000;
pub const DRAM_HIGH: u32 = 0x3FD0_0000;
pub const IROM_MASK_LOW: u32 = 0x4000_0000;
pub const IROM_MASK_HIGH: u32 = 0x4006_0000;
pub const DROM_MASK_LOW: u32 = 0x3FF0_0000;
pub const DROM_MASK_HIGH: u32 = 0x3FF2_0000;
pub const RTC_FAST_LOW: u32 = 0x600F_E000;
pub const RTC_FAST_HIGH: u32 = 0x6010_0000;
pub const RTC_SLOW_LOW: u32 = 0x5000_0000;
pub const RTC_SLOW_HIGH: u32 = 0x5000_2000;
pub const DBUS_LOW: u32 = 0x3C00_0000;
pub const DBUS_HIGH: u32 = 0x3E00_0000;
pub const IBUS_LOW: u32 = 0x4200_0000;
pub const IBUS_HIGH: u32 = 0x4400_0000;
/// GPIO matrix output signal of RMT TX channel 0 (soc/gpio_sig_map.h); channel n is this + n.
pub const RMT_SIG_OUT0: u32 = 81;
pub const MMU_TABLE: u32 = 0x600C_5000;
pub const MMU_ENTRIES: usize = 512;
pub const MMU_INVALID: u32 = 1 << 14;
pub const MMU_SPIRAM: u32 = 1 << 15;
pub const PAGE: u32 = 0x1_0000;
const _: () = {
    // EX173: a generated access derives its alignment from `addr - entry.lo`, so every mapping
    // this bus can build must start at least 16-byte aligned (the widest access is a PIE vector).
    assert!(PAGE.is_multiple_of(16) && DRAM_LOW.is_multiple_of(16) && IRAM_LOW.is_multiple_of(16) && IROM_MASK_LOW.is_multiple_of(16));
    assert!(DROM_MASK_LOW.is_multiple_of(16) && RTC_FAST_LOW.is_multiple_of(16) && RTC_SLOW_LOW.is_multiple_of(16));
    assert!(DBUS_LOW.is_multiple_of(16) && IBUS_LOW.is_multiple_of(16));
};

#[derive(emu_snap::Snap)]
pub struct SocBus {
    pub ble: esp_soc::ble::vhci::Ble,
    pub sram: Vec<u8>,
    pub irom: Vec<u8>,
    pub drom: Vec<u8>,
    pub rtc_fast: Vec<u8>,
    pub rtc_slow: Vec<u8>,
    pub flash: Vec<u8>,
    pub psram: Vec<u8>,
    pub mmu: [u32; MMU_ENTRIES],
    pub periph: Peripherals,
    pub board: Board,
    uart_pins: bool,
    /// emulated time at 240 MHz (`Soc::CPU_HZ`), whatever the CPU clock is
    pub cycles: u64,
    /// the CPU clock the firmware selected, against `cycles`
    pub cpu_clock: esp_soc::cpu_clock::CpuClock,
    pub last_fault: Option<(u32, bool)>,
    /// the last GDMA descriptor fault of GP-SPI2 and GP-SPI3 (`spi_host_index`)
    pub spi_dma_fault: [Option<DmaDescriptorFault>; 2],
    /// A GP-SPI transfer by DMA takes its time on the wire. Off, it ends at once: only for tests
    /// that compare the two.
    pub spi2_timing: bool,
    spi_scheduled: [Option<(u64, Spi2DmaCompletion)>; 2],
    /// GP-SPI transfers by DMA whose data began in PSRAM, for `--mutate psram-late`
    spi_from_psram: u32,
    spi_pins: [Option<esp_soc::board::SpiPins>; 2],
    /// The level GP-SPI2 and GP-SPI3 hold their clocks at between transfers
    /// (SPI_MISC.CK_IDLE_EDGE as last applied by CMD.UPDATE)
    pub(crate) spi_idle_high: [bool; 2],
    /// the output word and enables last handed to the board (`flush_gpio_changes`)
    pub(crate) reported_out: u64,
    pub(crate) reported_enable: u64,
    /// set by any peripheral write: interrupt lines must be re-evaluated before the next instruction
    pub irq_dirty: bool,
    /// GPIO edges for observers, while one wants them: (cycle, pin, level)
    pub gpio_events: Option<Vec<(u64, u8, bool)>>,
    pub debug: esp_soc::DebugFlags,
    /// Software TLB: the last resolved mapping per 64 KiB page, so loads, stores and fetches skip
    /// the address-range walk and the flash MMU. Cleared whenever the MMU changes.
    #[snap(with = "emu_core::bus::snap_tlb")]
    tlb: Vec<TlbEntry>,
    /// One version counter per `VPAGE`-byte page of every buffer, bumped by each write there. The
    /// decode and block caches store the versions they were built under, so a stale decode can
    /// never run. 256 bytes rather than 4 KiB because IRAM and DRAM are one SRAM: on the S3 the
    /// app's `.dram0.data` begins in the same 4 KiB as the end of IRAM text, and every global
    /// write was invalidating `_xt_context_save`.
    page_ver: Vec<u32>,
    /// first `page_ver` index of each buffer, by `SRC_*`
    ver_base: [u32; 7],
    /// shell-s2: moves with every change to a version `stable_pages` covers (flash pages). Starts at a
    /// per-bus base `BUS_EPOCHS` hands out, so equal epochs also mean the same bus (review B1).
    flash_epoch: u64,
    /// EX110: one flag per 64 KiB block of the `page_ver` index space (256 pages, the span of one
    /// TLB entry): some decode cache, block or region has recorded the version of a page in it, or
    /// of a page next to it. Never cleared while the buffers stand. `TlbEntry.code` copies it, so a
    /// write through a mapping whose whole block is unwatched can skip the version bump entirely.
    code_blk: Vec<u8>,
    /// Device time is advanced lazily: cycles accumulate here and the devices see them in one
    /// batch when a timer is due, a peripheral register is accessed, or the active-device
    /// backstop expires. Quiet devices allow a longer backstop.
    tick_pending: u32, tick_budget: u32,
    /// cycles from the last delivery to the next thing a device does, without the bounds of
    /// `tick_budget` (`next_event`; u64::MAX: nothing)
    event_in: u64,
    /// `cadence_active` as `refresh_tick_budget` found it
    cadence: bool,
    /// `M5EMU_EAGER_DEVICES`: device time is delivered at every round, as `esp_soc::devtime` does
    #[snap(skip)]
    eager: bool,
    /// EX133 virtual quanta: stop in front of device-register accesses / one was just refused.
    pub(crate) defer_mmio: bool, pub(crate) mmio_deferred: bool, pub vq_violations: u64,
    approximate_cache: Option<crate::approximate_cache::CacheTiming>,
    approximate_cache_pending: u32,
    approximate_cache_fast_internal: bool,
    approximate_cache_inline: bool,
    approximate_cache_yield_miss: bool,
    cache_resource: CacheResource,
    pub(crate) fetch_cache: xtensa_lx7::state::SharedFetchCache,
    /// The flash / PSRAM caches as the registers configure them, when memory timing is on.
    pub cache_model: Option<CacheModel>,
    /// the PWM signal on each pin as the board last heard of it
    pub(crate) pwm: esp_soc::board::PwmPins,
    board_edges: bool,
    /// slots on the line to each I2S receiver from a transmitter of the chip (`i2s_loop`)
    i2s_line: [std::collections::VecDeque<i16>; 2],
}

/// The caches' configuration as last read off the registers, and what the DCache counted.
#[derive(Clone, Debug, emu_snap::Snap)]
pub struct CacheModel {
    pub config: crate::cache::Config,
    pub flash_misses: u64,
    pub psram_misses: u64,
    /// cycles the CPUs stalled on DCache misses
    pub data_stall: u64,
}

/// One shared external resource, occupied only by priced fills/writebacks.
/// Requests within a compiled batch are serialized at its supplied start time.
#[derive(Default, emu_snap::Snap)]
struct CacheResource {
    enabled: bool,
    busy_until: u64,
    cursor: u64,
    core: usize,
    fill_cycles: u32,
    fill_service_cycles: u32,
    flash_timing: Option<(u32, u32)>, // demand readiness and shared-bus occupancy
    writeback_cycles: u32,
    wait_cycles: [u64; 2],
}

/// Asleep nothing runs but the RTC domain, whose timer names its own deadline: 1 ms for the rest.
const ASLEEP_TICK_DEFER: u32 = 240_000;
/// Preserve the original cadence whenever an active device lacks a deadline.
const MAX_TICK_DEFER: u32 = 256;
/// EX134: only quiet devices may use this longer backstop. The default stays below
/// one USB SOF period (60000 cycles); overrides are for explicit experiments.
const QUIET_TICK_DEFER: u32 = match option_env!("ESP32SIM_DEFER_BUILD") {
    Some(s) => { let b = s.as_bytes(); let (mut i, mut v) = (0, 0u32); while i < b.len() { v = v * 10 + (b[i] - b'0') as u32; i += 1; } v }
    None => 32768,
};

/// Buffer identifiers for resolved addresses.
pub const SRC_SRAM: u8 = 0; pub const SRC_IROM: u8 = 1; pub const SRC_FLASH: u8 = 2; pub const SRC_PSRAM: u8 = 3;
pub const SRC_DROM: u8 = 4; pub const SRC_RTC_FAST: u8 = 5; pub const SRC_RTC_SLOW: u8 = 6;
const TLB_SIZE: usize = xtensa_lx7::bus::TLB_ENTRIES;
/// Granularity of the write-version counters. Must exceed the longest block (`block::MAX_LEN` × 3 bytes).
const VPAGE_SHIFT: usize = xtensa_lx7::bus::VPAGE_SHIFT as usize;
const VPAGE_MASK: usize = (1 << VPAGE_SHIFT) - 1;
use xtensa_lx7::bus::{FastMem, TlbEntry};
#[inline(always)]
fn tlb_idx(addr: u32) -> usize { xtensa_lx7::bus::tlb_index(addr) }
/// Review B1: the next bus's `flash_epoch` base. A CPU whose caches outlive one bus must not match
/// another bus's epoch; 2^32 flash-version changes per bus before bases could meet.
static BUS_EPOCHS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

impl SocBus {
    pub(crate) fn cancel_spi2_timing(&mut self) { self.spi_scheduled = [None, None]; self.spi_pins = [None, None]; }

    pub fn new(flash_size: usize, psram_size: usize, mac: [u8; 6]) -> Self { Self::with_sizes(flash_size, psram_size, mac) }
    pub fn with_sizes(flash_size: usize, psram_size: usize, mac: [u8; 6]) -> Self {
        let bus_uninit = SocBus {
            ble: Default::default(),
            sram: vec![0; SRAM_SIZE], irom: vec![0; (IROM_MASK_HIGH - IROM_MASK_LOW) as usize], drom: vec![0; (DROM_MASK_HIGH - DROM_MASK_LOW) as usize],
            rtc_fast: vec![0; 8192], rtc_slow: vec![0; 8192], flash: vec![0xff; flash_size], psram: vec![0; psram_size],
            mmu: [MMU_INVALID; MMU_ENTRIES], periph: Peripherals::new(mac), board: Box::new(crate::board::NoBoard), uart_pins: false, cycles: 0, cpu_clock: esp_soc::cpu_clock::CpuClock::new(crate::periph::CPU_HZ), last_fault: None, spi_dma_fault: [None; 2], irq_dirty: false, gpio_events: None, debug: Default::default(), board_edges: true, i2s_line: Default::default(),
            spi2_timing: true, spi_scheduled: [None, None], spi_from_psram: 0, spi_pins: [None, None], spi_idle_high: [false; 2], reported_out: 0, reported_enable: 0,
            tlb: vec![TlbEntry::EMPTY; TLB_SIZE], page_ver: Vec::new(), ver_base: [0; 7], flash_epoch: BUS_EPOCHS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) << 32, code_blk: Vec::new(), tick_pending: 0, tick_budget: 0, event_in: 0, cadence: false, eager: std::env::var_os("M5EMU_EAGER_DEVICES").is_some(), defer_mmio: false, mmio_deferred: false, vq_violations: 0,
            approximate_cache: None, approximate_cache_pending: 0, approximate_cache_fast_internal: false, approximate_cache_inline: false,
            approximate_cache_yield_miss: false,
            cache_resource: CacheResource::default(),
            fetch_cache: xtensa_lx7::state::SharedFetchCache::default(),
            cache_model: None,
            pwm: esp_soc::board::PwmPins::new(49, crate::periph::CPU_HZ),
        };
        let mut b = bus_uninit;
        b.rebuild_page_table();
        b.refresh_cpu_clock();              // the crystal, as SYSTEM leaves reset
        b
    }

    /// Rough helper-path experiment. Disables direct memory access so reads and
    /// writes visit cache state. Enable before execution. No instruction costs.
    pub fn enable_approximate_cache(&mut self, config: crate::approximate_cache::CacheConfig) {
        self.cache_resource.fill_cycles = config.fill_cycles;
        self.cache_resource.fill_service_cycles = config.fill_cycles;
        self.cache_resource.flash_timing = None;
        self.cache_resource.writeback_cycles = config.writeback_cycles;
        self.approximate_cache = Some(crate::approximate_cache::CacheTiming::new(config));
        self.approximate_cache_pending = 0;
        self.approximate_cache_inline = false;
        self.approximate_cache_fast_internal = false;
        self.invalidate_tlb();
    }

    /// Chip reset drops shared cache contents and timing debt, not experiment settings.
    /// Reset in place so an inline cache view retains its backing allocation.
    pub(crate) fn reset_approximate_cache(&mut self) {
        if let Some(cache) = &mut self.approximate_cache { cache.reset(); }
        self.approximate_cache_pending = 0;
        self.cache_resource.busy_until = self.cycles;
        self.cache_resource.cursor = self.cycles;
        self.cache_resource.core = 0;
        self.cache_resource.wait_cycles = [0; 2];
    }

    /// Price flash and PSRAM accesses through models of the chip's ICache and DCache, shaped
    /// and priced by the registers firmware programs (`crate::cache`). The cores' fetch pricing
    /// (`Cpu::icache_fill`) must be switched on as well for the ICache to cost anything.
    pub fn enable_cache_model(&mut self) {
        let config = self.read_cache_config();
        let d = config.dcache;
        self.enable_approximate_cache(crate::approximate_cache::CacheConfig { capacity_bytes: d.bytes as usize, line_bytes: d.line, ways: d.ways as usize,
            hit_cycles: 0, fill_cycles: config.prices.psram_fill, writeback_cycles: config.prices.psram_flush });
        self.cache_model = Some(CacheModel { config, flash_misses: 0, psram_misses: 0, data_stall: 0 });
        self.apply_cache_config(config);
    }
    fn read_cache_config(&self) -> crate::cache::Config {
        crate::cache::Config::read(&self.periph, self.periph.extmem.read(0x60), self.periph.extmem.read(0x00))
    }
    /// Put the CPU on the 480 MHz PLL at 240 MHz, as the 2nd-stage bootloader's app hand-over
    /// does in the HLE boot (`SystemRegs::preset_after_bootloader`).
    pub fn run_cpu_at_240(&mut self) {
        self.periph.system.ram.write(0x10, (1 << 2) | 2);
        self.periph.system.ram.write(0x60, 1 << 10);
        self.refresh_cpu_clock();
    }
    /// Follow the CPU clock the SYSTEM registers select (`cache::cpu_hz`).
    pub(crate) fn refresh_cpu_clock(&mut self) {
        let hz = crate::cache::cpu_hz(&self.periph);
        let changed = self.cpu_clock.set_hz(hz);
        self.periph.uart_clocks();
        if changed && self.debug.has("clock") {
            eprintln!("[clock] {:.6} s: CPU at {} MHz", self.cycles as f64 / crate::periph::CPU_HZ as f64, hz as f64 / 1e6);
        }
    }
    /// Follow what firmware wrote to SPI0, EXTMEM or the clock selection.
    pub(crate) fn refresh_cache_config(&mut self) {
        let Some(model) = &self.cache_model else { return };
        let config = self.read_cache_config();
        if config != model.config { self.apply_cache_config(config); }
    }
    fn apply_cache_config(&mut self, config: crate::cache::Config) {
        let d = config.dcache;
        let shape = crate::approximate_cache::CacheConfig { capacity_bytes: d.bytes as usize, line_bytes: d.line, ways: d.ways as usize,
            hit_cycles: 0, fill_cycles: config.prices.psram_fill, writeback_cycles: config.prices.psram_flush };
        match &mut self.approximate_cache {
            Some(cache) if { let c = cache.config(); (c.capacity_bytes, c.line_bytes, c.ways) == (shape.capacity_bytes, shape.line_bytes, shape.ways) } => cache.set_writeback_cycles(shape.writeback_cycles),
            // a new geometry: the cache starts empty, as the ROM's mode change leaves it
            slot => *slot = Some(crate::approximate_cache::CacheTiming::new(shape)),
        }
        let r = &mut self.cache_resource;
        let p = config.prices;
        (r.fill_cycles, r.fill_service_cycles, r.flash_timing, r.writeback_cycles) = (p.psram_fill, p.psram_fill, Some((p.flash_fill, p.flash_fill)), p.psram_flush);
        let i = config.icache;
        self.fetch_cache.configure(i.bytes, i.ways, i.line);
        self.fetch_cache.set_fill(p.icache_fill);
        if let Some(model) = &mut self.cache_model { model.config = config; }
        if self.debug.has("cache") {
            eprintln!("[cache] {:.6} s: ICache {}, DCache {}; flash line {} SPI clocks at {} MHz = {} cycles, PSRAM line {} clocks at {} MHz = {} cycles (write-back {})",
                      self.cycles as f64 / crate::periph::CPU_HZ as f64, config.icache, config.dcache, config.flash.clocks, config.flash.mhz, p.flash_fill,
                      config.psram.clocks, config.psram.mhz, p.psram_fill, p.psram_flush);
        }
    }

    /// CMD.UPDATE applies SPI_MISC.CK_IDLE_EDGE: the idle clock level moves at once, so a
    /// change is an edge on the SCLK pad that a selected slave counts as a clock. Display
    /// drivers clock the dummy bit of a read this way (LovyanGFX's `Bus_SPI::beginRead`
    /// toggles the idle level up and back down between the command and the data).
    fn spi_apply_idle_level(&mut self, host: u8) {
        let high = self.periph.gpspi(host).read(0x20) & (1 << 29) != 0;
        let i = spi_host_index(host);
        if high == self.spi_idle_high[i] { return; }
        self.spi_idle_high[i] = high;
        if !self.board.uses_spi_pins() { return; }
        let sclk = self.periph.spi_pins(host).sclk;
        let changes: Vec<(u8, bool)> = (0..64u8).filter(|&p| sclk & (1u64 << p) != 0).map(|p| (p, high)).collect();
        if !changes.is_empty() { let out = self.board_out(); self.board.gpio_output_at(self.cycles, &changes, self.periph.gpio.enable, out); }
    }

    /// The output word as the pads carry it: GPIO_OUT, except the pads an SPI controller drives
    /// as chip selects, which stay high (inactive) between its transactions.
    pub(crate) fn board_out(&self) -> u64 { self.periph.gpio.out | self.periph.spi_cs_pads() }

    /// Hand the GPIO changes since the last call to the board, at the levels the pads carry: a
    /// pad that became a chip select (or stopped being one) changes level as well.
    pub(crate) fn flush_gpio_changes(&mut self) {
        let out = self.board_out();
        let mut changes = std::mem::take(&mut self.periph.gpio.changes);
        for c in &mut changes { c.1 = out & (1u64 << c.0) != 0; }
        let mut moved = (out ^ self.reported_out) & self.periph.gpio.enable & !changes.iter().fold(0u64, |m, c| m | 1 << c.0);
        while moved != 0 {
            let pin = moved.trailing_zeros() as u8;
            changes.push((pin, out & (1u64 << pin) != 0));
            moved &= moved - 1;
        }
        self.reported_out = out;
        if changes.is_empty() && self.reported_enable == self.periph.gpio.enable { return; }
        self.reported_enable = self.periph.gpio.enable;
        if let Some(events) = &mut self.gpio_events { for &(pin, level) in &changes { events.push((self.cycles, pin, level)); } }
        self.pwm.speaker.gpio(self.cycles, &changes);
        self.board.gpio_output_at(self.cycles, &changes, self.periph.gpio.enable, out);
    }

    pub fn approximate_cache_stats(&self) -> Option<crate::approximate_cache::CacheAccess> {
        self.approximate_cache.as_ref().map(|cache| cache.stats())
    }
    /// Keep internal SRAM on the generated direct path while external data uses priced helpers.
    pub fn set_approximate_cache_fast_internal(&mut self, enabled: bool) {
        self.approximate_cache_fast_internal = enabled;
        self.invalidate_tlb();
    }
    /// Reuse the existing compiled helper exit to schedule the first cache miss promptly.
    pub fn set_approximate_cache_yield_miss(&mut self, enabled: bool) {
        self.approximate_cache_yield_miss = enabled;
    }

    pub fn take_approximate_cache_penalty(&mut self) -> u32 {
        std::mem::take(&mut self.approximate_cache_pending)
    }

    /// Enable before execution, together with the earliest-ready compiled scheduler.
    pub fn set_approximate_cache_contention(&mut self, enabled: bool) {
        self.cache_resource.enabled = enabled;
        self.cache_resource.busy_until = self.cycles;
        self.cache_resource.cursor = self.cycles;
        self.cache_resource.wait_cycles = [0; 2];
    }
    pub fn approximate_cache_wait_cycles(&self) -> [u64; 2] { self.cache_resource.wait_cycles }
    /// Hypothesis: requested data can be ready before the external line burst finishes.
    /// CPU readiness remains CacheConfig.fill_cycles; default service equals readiness.
    pub fn set_approximate_cache_fill_service(&mut self, cycles: u32) -> bool {
        if cycles < self.cache_resource.fill_cycles { return false; }
        self.cache_resource.fill_service_cycles = cycles;
        true
    }

    /// Optional flash-only timing experiment. Configure the common cache first;
    /// absent this override, flash and PSRAM retain the common readiness/service.
    pub fn set_approximate_flash_timing(&mut self, ready: u32, service: u32) -> bool {
        if self.approximate_cache.is_none() || service < ready { return false; }
        self.cache_resource.flash_timing = Some((ready, service));
        true
    }

    #[cfg_attr(not(target_arch = "wasm32"), inline(always))]
    #[cfg_attr(target_arch = "wasm32", inline)]
    fn price_cached_data(&mut self, entry: TlbEntry, address: u32, width: u32, write: bool) {
        if !matches!(entry.src as u8, SRC_FLASH | SRC_PSRAM) { return; }
        if let Some(cache) = &mut self.approximate_cache {
            // Physical offset plus resource distinguishes flash from PSRAM and
            // recognizes virtual aliases. Both cores share this bus/cache.
            let key = (entry.src << 28) | (entry.off + address - entry.lo);
            let resource = &mut self.cache_resource;
            let common = (resource.fill_cycles, resource.fill_service_cycles);
            let (ready, service) = if entry.src as u8 == SRC_FLASH {
                resource.flash_timing.unwrap_or(common)
            } else { common };
            let result = cache.access_with_fill_cycles(key, width, write, ready);
            if resource.enabled {
                let mut wait = 0u64;
                // Dirty victims finish before refill. Writes do not have an early-ready split.
                for _ in 0..result.dirty_writebacks {
                    wait = wait.saturating_add(resource.reserve(resource.writeback_cycles, resource.writeback_cycles));
                }
                for _ in 0..result.line_fills {
                    wait = wait.saturating_add(resource.reserve(ready, service));
                }
                resource.wait_cycles[resource.core] = resource.wait_cycles[resource.core].saturating_add(wait);
                // Requested-data readiness is already included in extra_cycles below.
                self.approximate_cache_pending = self.approximate_cache_pending
                    .saturating_add(wait.min(u32::MAX as u64) as u32);
            }
            self.approximate_cache_pending = self.approximate_cache_pending
                .saturating_add(result.extra_cycles.min(u32::MAX as u64) as u32);
            if let Some(model) = &mut self.cache_model {
                if entry.src as u8 == SRC_FLASH { model.flash_misses += result.line_fills } else { model.psram_misses += result.line_fills }
                model.data_stall += result.extra_cycles;
            }
        }
    }

    /// Clear both I2C buses, including directly attached devices. Call before
    /// The flash chip's JEDEC ID (manufacturer, type, capacity): firmware picks its flash driver
    /// by it, and only some drivers address more than 16 MB.
    pub fn set_flash_id(&mut self, id: [u8; 3]) { self.periph.spi0.jedec = id; self.periph.spi1.jedec = id; }
    /// The flash is an octal part: EFUSE_FLASH_TYPE (bit 9 of EFUSE_RD_REPEAT_DATA3, IDF v5.5.2
    /// soc/esp32s3/register/soc/efuse_reg.h L599-605, "1: eight lines") is burnt, which makes
    /// ESP-IDF switch the flash to OPI (`esp_opiflash_init`).
    pub fn set_flash_octal(&mut self) { let v = self.periph.efuse.ram.read(0x3c); self.periph.efuse.ram.write(0x3c, v | 1 << 9); }
    /// `attach_board_devices` when replacing a board or rebuilding its device list.
    pub fn clear_i2c_devices(&mut self) {
        for bus in &mut self.periph.i2c { bus.clear_devices(); }
    }

    /// Attach fresh peripheral-side devices and restore the levels driven by the persistent board.
    pub fn attach_board_devices(&mut self) {
        self.board.set_time_base(crate::periph::CPU_HZ);    // the board counts time in this bus's cycles
        self.uart_pins = self.board.uses_uart_pins();
        self.periph.sdmmc.board_cards = self.board.sd_cards();
        self.periph.usb_otg.device = self.board.usb_device();
        self.board_edges = self.board.uses_gpio_edges();
        self.pwm.speaker.attach(&*self.board);
        for (bus, address, device) in self.board.i2c_devices() {
            self.periph.i2c[bus as usize].attach(address, device);
        }
        self.irq_dirty |= { let (up, down) = self.board.board_pulls(); self.periph.gpio.set_board_pulls(up, down) | self.periph.gpio.set_board_wires(self.board.board_wires()) };
        for (pin, level) in self.board.input_levels() {
            self.irq_dirty |= self.periph.gpio.set_input(pin, level);
        }
        // Restored input edges and the board's own deadline can activate device work.
        self.refresh_tick_budget();
        for pin in self.board.released_inputs() { esp_soc::SocBus::gpio_release_input(self, pin); }
    }

    /// Time until deferred device work must run. The bounded fallback covers devices without
    /// an explicit timer deadline.
    pub fn next_deadline(&self) -> u64 { self.tick_budget.saturating_sub(self.tick_pending).max(1) as u64 }
    /// `next_deadline` without the bounds on how long device work may be put off; for devices that
    /// move without naming a deadline, a step of `MAX_TICK_DEFER` from now.
    pub fn next_event(&self) -> Option<u64> {
        let event = (self.event_in != u64::MAX).then(|| self.event_in.saturating_sub(u64::from(self.tick_pending)).max(1));
        if self.cadence { Some(event.map_or(u64::from(MAX_TICK_DEFER), |e| e.min(u64::from(MAX_TICK_DEFER)))) } else { event }
    }

    /// Size the per-page version table to the buffers. Call after replacing `flash` or `psram`.
    pub fn rebuild_page_table(&mut self) {
        let sizes = [self.sram.len(), self.irom.len(), self.flash.len(), self.psram.len(), self.drom.len(), self.rtc_fast.len(), self.rtc_slow.len()];
        let mut base = 0u32;
        for (i, n) in sizes.iter().enumerate() { self.ver_base[i] = base; base += ((n + VPAGE_MASK) >> VPAGE_SHIFT) as u32; }
        self.page_ver = vec![0; base as usize + 1];
        // Small buffers can share a version block; marking it conservatively watches both.
        // An entry covers at most 64 KiB, hence at most two blocks. Keep marks across a resize: forgetting one could let a write to watched code skip its version bump.
        self.code_blk.resize((self.page_ver.len() >> 8) + 2, 0);
        self.invalidate_tlb();
    }

    /// EX110: is any page of the 64 KiB block holding version page `p` watched by decoded code?
    /// Unknown indices answer yes, so a mapping outside the table never skips bookkeeping.
    #[inline(always)]
    fn blk_watched(&self, p: u32) -> bool { self.code_blk.get((p >> 8) as usize).copied().unwrap_or(1) != 0 }

    /// Forget every cached mapping. Anything that re-points the flash MMU must call this.
    /// A remap changes which bytes a cache-window pc refers to without any write happening, so
    /// the flash and PSRAM page versions are bumped too: that is what invalidates decoded
    /// instructions and blocks that were built through the old mapping. Shared fetch tags
    /// are virtual, so remapping also makes the shared instruction cache cold.
    pub fn invalidate_tlb(&mut self) {
        self.fetch_cache.reset();
        for e in self.tlb.iter_mut() { *e = TlbEntry::EMPTY; }
        let (a, b) = (self.ver_base[SRC_FLASH as usize] as usize, self.ver_base[SRC_DROM as usize] as usize);
        for v in &mut self.page_ver[a..b] { *v = v.wrapping_add(1); }          // flash then psram
        self.flash_epoch += 1;
    }

    /// shell-s2: versions `first..=last` changed; move the epoch if `stable_pages` covers one.
    #[inline(always)]
    pub(crate) fn touched(&mut self, first: usize, last: usize) {
        let (lo, hi, _) = Bus::stable_pages(self);
        if first < hi as usize && last >= lo as usize { self.flash_epoch += 1; }
    }

    #[inline(always)]
    fn buf(&self, src: u8) -> &Vec<u8> {
        match src { SRC_SRAM => &self.sram, SRC_IROM => &self.irom, SRC_FLASH => &self.flash, SRC_PSRAM => &self.psram,
                    SRC_DROM => &self.drom, SRC_RTC_FAST => &self.rtc_fast, _ => &self.rtc_slow }
    }
    #[inline(always)]
    fn buf_mut(&mut self, src: u8) -> &mut Vec<u8> {
        match src { SRC_SRAM => &mut self.sram, SRC_IROM => &mut self.irom, SRC_FLASH => &mut self.flash, SRC_PSRAM => &mut self.psram,
                    SRC_DROM => &mut self.drom, SRC_RTC_FAST => &mut self.rtc_fast, _ => &mut self.rtc_slow }
    }

    /// The mapping covering `addr`, from the TLB or by walking the address map.
    #[inline(always)]
    fn lookup(&mut self, addr: u32) -> Option<TlbEntry> {
        let e = self.tlb[tlb_idx(addr)];
        if addr >= e.lo && addr < e.hi { Some(e) } else { self.tlb_fill(addr) }
    }

    /// Walk the address map for the 64 KiB page holding `addr` and remember it.
    fn tlb_fill(&mut self, addr: u32) -> Option<TlbEntry> {
        let page = addr & !0xffff;
        let region = |lo: u32, hi: u32, src: u8, w: bool| -> TlbEntry {
            let lo_ = page.max(lo); let hi_ = (page + 0x10000).min(hi);
            TlbEntry { lo: lo_, hi: hi_, base: std::ptr::null_mut(), off: lo_ - lo, vbase: 0, src: src as u32, writable: w as u16, code: 1, #[cfg(target_arch = "wasm32")] span: 0 }
        };
        let mut e = match addr {
            DRAM_LOW..=0x3FCF_FFFF => { let mut e = region(DRAM_LOW, 0x3FD0_0000, SRC_SRAM, true); e.off += 0x8000; e }
            IRAM_LOW..=0x403D_FFFF => region(IRAM_LOW, 0x403E_0000, SRC_SRAM, true),
            IROM_MASK_LOW..=0x4005_FFFF => region(IROM_MASK_LOW, 0x4006_0000, SRC_IROM, false),
            DROM_MASK_LOW..=0x3FF1_FFFF => region(DROM_MASK_LOW, 0x3FF2_0000, SRC_DROM, false),
            RTC_FAST_LOW..=0x600F_FFFF => region(RTC_FAST_LOW, 0x6010_0000, SRC_RTC_FAST, true),
            RTC_SLOW_LOW..=0x5000_1FFF => region(RTC_SLOW_LOW, 0x5000_2000, SRC_RTC_SLOW, true),
            DBUS_LOW..=0x3DFF_FFFF | IBUS_LOW..=0x43FF_FFFF => {
                let linear = addr & 0x1FF_FFFF;
                let entry = self.mmu[(linear >> 16) as usize];
                if entry & MMU_INVALID != 0 { return None; }
                let off = (entry & 0x3fff) as usize * PAGE as usize;
                let (src, w) = if entry & MMU_SPIRAM != 0 { (SRC_PSRAM, true) } else { (SRC_FLASH, false) };
                if off + PAGE as usize > self.buf(src).len() { return None; }
                TlbEntry { lo: page, hi: page + 0x10000, base: std::ptr::null_mut(), off: off as u32, vbase: 0, src: src as u32, writable: w as u16, code: 1, #[cfg(target_arch = "wasm32")] span: 0 }
            }
            _ => return None,
        };
        e.vbase = self.ver_base[e.src as usize] + (e.off as usize >> VPAGE_SHIFT) as u32;
        // EX110: an entry spans at most 64 KiB, so its pages lie in at most two blocks.
        e.code = (self.blk_watched(e.vbase) || self.blk_watched(e.vbase + ((e.hi - e.lo - 1) >> VPAGE_SHIFT))) as u16;
        let off = e.off as usize;
        e.base = self.buf_mut(e.src as u8).as_mut_ptr().wrapping_add(off);
        // EX173: generated probes test `addr - lo` against this span, and derive an access's
        // alignment from the same difference, so every mapping starts 16-byte aligned.
        debug_assert_eq!(e.lo % 16, 0);
        let e = e.with_span();
        // Do not publish external mappings to generated loads/stores while pricing cache accesses.
        // Returning the mapping still lets the slow accessor perform this one access.
        if !(self.approximate_cache.is_some() && self.approximate_cache_fast_internal && !self.approximate_cache_inline
            && matches!(e.src as u8, SRC_FLASH | SRC_PSRAM)) {
            self.tlb[tlb_idx(addr)] = e;
        }
        Some(e)
    }

    /// Record that `len` bytes at `off` of the page group starting at `vbase` changed. An
    /// instruction can begin up to two bytes before a page boundary, so the previous page is
    /// bumped too when the write touches the first bytes of one. EX110: guest stores call this
    /// only through a mapping with `code != 0`; every other caller bumps unconditionally.
    #[inline(always)]
    fn bump(&mut self, vbase: u32, off: usize, len: usize) {
        let p = vbase as usize + (off >> VPAGE_SHIFT);
        self.page_ver[p] = self.page_ver[p].wrapping_add(1);
        let last = vbase as usize + ((off + len - 1) >> VPAGE_SHIFT);
        if last != p { self.page_ver[last] = self.page_ver[last].wrapping_add(1); }
        if off & VPAGE_MASK < emu_core::bus::PREV_PAGE_BYTES as usize && p > 0 { self.page_ver[p - 1] = self.page_ver[p - 1].wrapping_add(1); }
        self.touched(p.saturating_sub(1), last);
    }

    /// EX110: watch page `vidx` from now on. A code page also marks its neighbors' blocks,
    /// because `bump` moves the page before a write in the first three bytes of a page and the
    /// page after a write that spans one: if the written page's own block is unwatched, then no
    /// consumer depends on any of the three, and the whole bump can go. Published entries are
    /// dropped so that generated code reloads the new flag; no byte changed, so no version moves.
    fn watch_code_page(&mut self, vidx: u32) {
        let mut changed = false;
        for p in [vidx.saturating_sub(1), vidx, vidx.saturating_add(1)] {
            if let Some(f) = self.code_blk.get_mut((p >> 8) as usize) { if *f == 0 { *f = 1; changed = true; } }
        }
        if changed { for e in self.tlb.iter_mut() { *e = TlbEntry::EMPTY; } }
    }

    /// Record a write done behind the bus's back (image loaders, the SPI flash controller).
    pub fn note_written(&mut self, src: u8, off: usize, len: usize) {
        if len == 0 { return; }
        let vbase = self.ver_base[src as usize];
        let (first, last) = (off >> VPAGE_SHIFT, (off + len - 1) >> VPAGE_SHIFT);
        for p in first..=last { let i = vbase as usize + p; if i < self.page_ver.len() { self.page_ver[i] = self.page_ver[i].wrapping_add(1); } }
        if off & VPAGE_MASK < emu_core::bus::PREV_PAGE_BYTES as usize && first > 0 { if let Some(v) = self.page_ver.get_mut(vbase as usize + first - 1) { *v = v.wrapping_add(1); } }
        self.touched((vbase as usize + first).saturating_sub(1), vbase as usize + last);
    }

    #[inline]
    fn is_periph(addr: u32) -> bool { (PERIPH_BASE..PERIPH_END).contains(&addr) }
    /// Reserved addresses of the peripheral bus between the last register block and RTC FAST
    /// memory, and above it up to 0x6100_0000: nothing answers there, and the real chip reads 0
    /// and drops writes rather than raising an exception — the mask ROM's `uart_tx_one_char`
    /// polls UART "0xFF" at 0x60FF_E01C when IDF set the ROM's console to none, which firmware
    /// with `CONFIG_ESP_CONSOLE_NONE` does on core 1 (guess from that firmware running on the board).
    fn is_reserved_periph(addr: u32) -> bool { (PERIPH_END..RTC_FAST_LOW).contains(&addr) || (RTC_FAST_HIGH..0x6100_0000).contains(&addr) }

    /// Reserved addresses of the data bus above the mask ROM (S3 TRM v1.8, table 4.3-1): a word read
    /// gives 0 and no exception, a guess from esptool-js 0.7.1, which has the mask ROM read the
    /// ESP32's eFuse registers (0x3FF5_A00C) on every S3 it starts its stub on, and goes on
    /// (https://github.com/espressif/esptool-js/blob/aecaafdae3778599b59a6bf8697ed616df9cf75a/src/esploader.ts#L1486).
    fn is_reserved_data(addr: u32) -> bool { (DROM_MASK_HIGH..0x4000_0000).contains(&addr) }

    fn periph_read(&mut self, addr: u32) -> u32 {
        if (MMU_TABLE..MMU_TABLE + (MMU_ENTRIES as u32) * 4).contains(&addr) {
            return self.mmu[((addr - MMU_TABLE) >> 2) as usize];
        }
        self.vq_backstop(addr);
        self.flush_ticks();                                         // registers must show exact time
        // IDF v5.5.4 components/soc/esp32s3/register/soc/gpio_reg.h: GPIO_IN/IN1.
        if self.board_edges && matches!(addr & !3, 0x6000_403c | 0x6000_4040) {
            self.irq_dirty |= esp_soc::gpio::deliver_board_inputs(&mut *self.board, &mut self.periph.gpio, &mut self.gpio_events, self.cycles);
            self.refresh_tick_budget();
        }
        self.periph.read32(addr)
    }
    /// EX133: every device-register access must have been deferred out of a multi-quantum run.
    /// One that was not (a PIE or MAC16 word access; nothing real does this) saw early time.
    #[inline]
    fn vq_backstop(&mut self, addr: u32) {
        if self.defer_mmio { assert!(option_env!("ESP32SIM_VQ_STRICT").is_none(), "EX133: undeferred device access at {addr:#x}"); self.vq_violations += 1; if self.vq_violations == 1 { eprintln!("[emu] EX133: undeferred device access at {addr:#x}, pc {:#x}", self.periph.misc.cur_pc); } }
    }
    fn periph_write(&mut self, addr: u32, v: u32) {
        self.vq_backstop(addr);
        self.periph_write_inner(addr, v);
        self.refresh_tick_budget();   // the write may have armed something
        // a DMA channel started or stopped does its first step at the next round
        if (addr - PERIPH_BASE) >> 12 == 0x3f { self.tick_budget = 1; }
    }
    fn periph_write_inner(&mut self, addr: u32, v: u32) {
        if (MMU_TABLE..MMU_TABLE + (MMU_ENTRIES as u32) * 4).contains(&addr) {
            let i = ((addr - MMU_TABLE) >> 2) as usize;
            if self.mmu[i] != v & 0xffff { self.mmu[i] = v & 0xffff; self.invalidate_tlb(); }
            return;
        }
        self.deliver_ticks();
        let a = addr & !3;
        // mmio-s1: SPI2 and GDMA writes reach only those two devices' sources (and RAM, the board),
        // so they re-derive interrupt lines only when one of those sources moved.
        let spi = matches!(a >> 12, 0x60024 | 0x60025 | 0x6003f);
        let sources = |p: &Peripherals| (p.spi2.irq(), p.spi3.irq(), esp_periph::Device::irq_sources(&p.gdma));
        let before = if spi { sources(&self.periph) } else { (false, false, 0) };
        // CMD of GP-SPI2 (0x6002_4000) or GP-SPI3 (0x6002_5000)
        let cmd_of = match a { 0x6002_4000 => Some(2u8), 0x6002_5000 => Some(3u8), _ => None };
        if let Some(host) = cmd_of.filter(|_| v & (1 << 24) != 0) {
            self.spi_dma_fault[spi_host_index(host)] = None;
            self.spi_scheduled[spi_host_index(host)] = None;
        }
        // GDMA block: OUT_RST (0x60) or an OUT_LINK START/RESTART (0x80) on the
        // scheduled SPI2 source channel discards the transaction: the payload was
        // snapshotted for a chain that no longer exists, so hardware-model semantics
        // are abort without TRANS_DONE. OUT_LINK STOP only stops later fetches and
        // plain W1C interrupt clears or configuration writes never cancel.
        for host in [2u8, 3] {
            let Some((_, completion)) = &self.spi_scheduled[spi_host_index(host)] else { continue };
            if a >= PERIPH_BASE + 0x3f_000 && a < PERIPH_BASE + 0x3f_000 + crate::periph::GDMA_CH_STRIDE * crate::periph::GDMA_CHANNELS as u32 {
                let offset = a & 0xfff;
                let (channel, register) = ((offset / crate::periph::GDMA_CH_STRIDE) as usize, offset % crate::periph::GDMA_CH_STRIDE);
                if channel == completion.channel
                    && ((register == 0x60 && v & 1 != 0) || (register == 0x80 && v & ((1 << 21) | (1 << 22)) != 0))
                {
                    if self.periph.gpspi(host).log { eprintln!("[spi{host}] DMA source reset/rebound: aborting scheduled transfer"); }
                    self.spi_scheduled[spi_host_index(host)] = None;
                    self.periph.gpspi(host).fail_dma_tx();
                }
            }
        }
        let old_input = self.periph.gpio.input;
        let old_gpio_out = self.periph.gpio.out;
        let old_gpio_enable = self.periph.gpio.enable;
        if let Some(host) = cmd_of.filter(|&h| v & (1 << 24) != 0 && !self.periph.gpspi(h).has_pending_transfer()) {
            self.spi_pins[spi_host_index(host)] = self.board.uses_spi_pins().then(|| self.periph.spi_pins(host));
        }
        self.periph.write32(a, v);
        if let Some(host) = cmd_of.filter(|_| v & (1 << 23) != 0) { self.spi_apply_idle_level(host); }
        // LCD_CAM LCD_USER: LCD_START of an i80 transaction
        if a == 0x6004_1014 && self.periph.lcd_cam.i80_start { self.lcd_i80_start(); }
        // SPI0, EXTMEM, SYSTEM: what the caches look like and what a miss costs may have changed
        if matches!(a >> 12, 0x60003 | 0x600c4 | 0x600c0) { self.refresh_cache_config(); }
        // SYSTEM_CPU_PER_CONF, SYSTEM_SYSCLK_CONF: the CPU clock
        if matches!(a, 0x600c_0010 | 0x600c_0060) { self.refresh_cpu_clock(); }
        // LEDC, MCPWM0/1, the GPIO matrix, the clock gates: what the pins' PWM signals are
        if matches!(a >> 12, 0x60019 | 0x6001e | 0x6002c | 0x60004 | 0x600c0) { self.deliver_pwm(); }
        // the GPIO matrix and IO_MUX decide which pads a peripheral drives
        if old_gpio_out != self.periph.gpio.out || old_gpio_enable != self.periph.gpio.enable || matches!(a >> 12, 0x60004 | 0x60009) {
            self.flush_gpio_changes();
        }
        if let Some(port) = match a { 0x60000000 => Some(0), 0x60010000 => Some(1), 0x6002e000 => Some(2), _ => None } {
            if self.uart_pins { self.board.uart_tx(self.cycles, self.periph.uart_route(port), v as u8); }
        }
        for host in [2, 3] { self.complete_spi_dma(host); self.deliver_spi_transfer(host); }
        if self.periph.sdmmc.pending() { self.run_sdmmc(); }
        // Resolved output changes can raise edge or level input interrupts.
        if spi {
            self.irq_dirty |= before != sources(&self.periph);
        } else if !(0x6000_4004..=0x6000_4018).contains(&a) {
            self.irq_dirty = true;
        } else {
            self.irq_dirty |= self.periph.fabric.watched() || (old_input ^ self.periph.gpio.input) & self.periph.gpio.int_ena_pins != 0;
        }
        if self.periph.spi_exec {
            self.periph.spi_exec = false;
            self.periph.spi1.missed = self.periph.sampling_missed();
            self.periph.spi1.execute(&mut self.flash, &mut self.psram);
            for (m, off, len) in std::mem::take(&mut self.periph.spi1.dirty) { self.note_written(match m { crate::periph::DirtyMem::Flash => SRC_FLASH, crate::periph::DirtyMem::Psram => SRC_PSRAM }, off, len); }
        }
    }

    fn now_us(&self) -> u64 { self.cycles / (crate::periph::CPU_HZ / 1_000_000) }

    /// The SD host's command and its data, through memory as the IDMAC sees it.
    fn run_sdmmc(&mut self) {
        let mut host = std::mem::take(&mut self.periph.sdmmc);
        host.run(&mut SdmmcMemory(self));
        self.periph.sdmmc = host;
        self.irq_dirty = true;
    }

    /// WiFi MAC transmit: fetch the queued frames from their DMA descriptors and complete them.
    fn wifi_tx_step(&mut self) {
        let pending = std::mem::take(&mut self.periph.wifi.tx_pending);
        for (slot, desc) in pending {
            let dw0 = self.read32_unpriced(desc).unwrap_or(0); let pkt = self.read32_unpriced(desc + 4).unwrap_or(0);
            // the length counts the FCS, as the slot's PLCP LENGTH does (its field reads the same): the
            // MAC writes it, memory holds whatever was there
            let len = (((dw0 >> 12) & 0xfff) as usize).saturating_sub(4);
            let mut frame = Vec::with_capacity(len);
            for i in 0..len { frame.push(self.read8_unpriced(pkt + i as u32).unwrap_or(0)); }
            if self.periph.wifi.log || self.debug.has("wifi-frames") { eprintln!("[wifi] TX slot {} desc {:#010x} pkt {:#010x} {}", slot, desc, pkt, world::wifi::describe(&frame)); }
            let now_us = self.now_us();
            // the rate the library chose: the slot's PLCP1 word (`mac_tx_set_plcp1`, 0x6003_42F8 - 76 × slot)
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
        let busy = { let d = self.periph.wifi.rx_filled_desc; d != 0 && self.read32_unpriced(d).unwrap_or(0) & world::wifi::RX_DESC_HAS_DATA != 0 };
        let rx = RxView { free_descriptors: u32::from(!busy), free_bytes: 0, paced: true };
        let Some(ppdu) = self.periph.wifi.air.rx_due(now_us, &rx) else { return };
        let mut accepted = 0u64;
        for (i, frame) in ppdu.mpdus.iter().enumerate() {
            if self.wifi_rx_deliver(frame, &ppdu.meta) { accepted |= 1 << i; }
        }
        self.periph.wifi.air.rx_result(ppdu.id, accepted, now_us);
    }

    /// One received frame into the RX ring (`esp_soc::rx_ring`), behind its `rx_ctrl` header, and the RX event.
    #[allow(clippy::identity_op, reason = "rx_state zero remains visible in the packed descriptor layout")]
    fn wifi_rx_deliver(&mut self, frame: &[u8], meta: &RxMeta) -> bool {
        let (chan, log) = (meta.channel as u32, self.periph.wifi.air.logs_frames());
        // rx_ctrl word 0 (silicon: a real broadcast beacon reads 0x111b20ad — bit 28 set, signed rssi in the low
        // byte). The MAC has already address-filtered, so every delivered frame is "for us"; use the same flags
        // for unicast and broadcast (an invented "filter_match" nibble made the blob discard unicast frames).
        // filter-match nibble (silicon: broadcast beacon reads bit 28). A frame the hardware accepted because
        // addr1 is our unicast MAC must carry the unicast-match bit (29), not the broadcast bit (28), or
        // wDev_IndicateFrame drops it as "not for me".
        let bcast = frame.len() >= 5 && frame[4] & 1 == 1;
        // filter-match nibble: bit 28 is the "accepted by the address filter" bit the blob's RX path
        // requires (silicon: a broadcast beacon reads 0x111b20ad); unicast frames add bit 29.
        let fm = if bcast { 1u32 << 28 } else { (1u32 << 28) | (1u32 << 29) };
        // signed RSSI in dBm in the low byte, the rate and HT fields as `wifi_pkt_rx_ctrl_t`
        let (phy0, w1) = esp_soc::rx_ctrl::phy_words(meta.phy, meta.ampdu);
        let w0: u32 = fm | phy0 | (meta.rssi_dbm as u8 as u32);
        let w2: u32 = (meta.ampdu.map_or(0, |(n, _)| n as u32) << 8) | (chan << 16) | (chan << 20);   // ampdu_cnt, channel, secondary
        let w5: u32 = meta.noise_dbm as u8 as u32;                                         // noise floor (signed dBm)
        let w11: u32 = ((frame.len() + 4) as u32 & 0xfff) | (0 << 24);                    // sig_len (incl. FCS), rx_state OK
        let header: Vec<u8> = [w0, w1, w2, meta.timestamp_us as u32, 0, w5, 0, 0, 0, 0, 0, w11].iter().flat_map(|w| w.to_le_bytes()).collect();
        // a filled descriptor has has_data and keeps its owner bit (verified on silicon 2026-08-25: dw0=0xc0..)
        let list = esp_soc::rx_ring::RxList { base: crate::periph::DMA_ADDR_BASE, length_bits: 12 };
        let first = self.periph.wifi.rx_next;
        let Some(esp_soc::rx_ring::Filled { last: desc, next }) = list.store(self, first, &header, esp_soc::rx_ring::stored_mpdu(frame, true)) else { return false };
        let w = &mut self.periph.wifi;
        w.rx_last = (desc & 0xf_ffff) | (1 << 24); w.rx_next = next & 0xf_ffff; w.rx_filled_desc = desc; w.events |= (1 << 14) | (1 << 24);   // RX data (wDev_ProcessFiq tests 0x1004000)   // registers hold masked descriptor addrs; rx_last has a 0x01 prefix (silicon)
        if log { let d = world::wifi::describe(frame); if d.contains("auth")||d.contains("assoc") { eprintln!("[wifi] RX AUTH/ASSOC -> desc {:#010x} {}", desc, d); } else { eprintln!("[wifi] RX -> desc {:#010x} {}", desc, d); } }
        self.irq_dirty = true;
        true
    }

    pub(crate) fn flash_off(&mut self, addr: u32) -> Option<usize> {
        let e = self.lookup(addr)?;
        (e.src as u8 == SRC_FLASH).then_some(e.off as usize + (addr - e.lo) as usize)
    }

    pub fn load_bytes(&mut self, addr: u32, data: &[u8]) -> Result<(), String> {
        for (i, b) in data.iter().enumerate() {
            let a = addr.wrapping_add(i as u32);
            let Some(e) = self.lookup(a) else { return Err(format!("load: address {:#010x} not mapped", a)) };
            let o = e.off as usize + (a - e.lo) as usize;
            self.buf_mut(e.src as u8)[o] = *b;
            self.bump(e.vbase, o - e.off as usize, 1);
        }
        Ok(())
    }
}

impl esp_soc::rx_ring::RxMemory for SocBus {
    fn rx_word(&mut self, addr: u32) -> u32 { self.read32_unpriced(addr).unwrap_or(0) }
    fn rx_store(&mut self, addr: u32, data: &[u8]) -> bool {
        data.iter().enumerate().all(|(i, &b)| self.write8_unpriced(addr.wrapping_add(i as u32), b).is_ok())
    }
}

impl CacheResource {
    fn reserve(&mut self, ready: u32, service: u32) -> u64 {
        if service == 0 { return 0; }
        let start = self.cursor.max(self.busy_until);
        let wait = start - self.cursor;
        self.cursor = start.saturating_add(u64::from(ready));
        self.busy_until = start.saturating_add(u64::from(service));
        wait
    }
}

impl SocBus {
    // Const specialization keeps origin checks and CPU pricing out of DMA/host accessors.
    fn read8_access<const CPU: bool>(&mut self, addr: u32) -> Result<u8, Fault> {
        // a byte or halfword access to a register is a word access (`esp_periph::mmio::subword_load`)
        if Self::is_periph(addr) { return Ok(esp_periph::mmio::subword_load(self.periph_read(addr & !3), addr, 1) as u8); }
        let Some(e) = self.lookup(addr) else { self.last_fault = Some((addr, false)); return Err(Fault::Unmapped) };
        if CPU { self.price_cached_data(e, addr, 1, false); }
        Ok(self.buf(e.src as u8)[e.off as usize + (addr - e.lo) as usize])
    }
    fn read16_access<const CPU: bool>(&mut self, addr: u32) -> Result<u16, Fault> {
        if Self::is_periph(addr) { return Ok(esp_periph::mmio::subword_load(self.periph_read(addr & !3), addr, 2) as u16); }
        match self.lookup(addr) {
            Some(e) if e.hi - addr >= 2 => { if CPU { self.price_cached_data(e, addr, 2, false); } let o = e.off as usize + (addr - e.lo) as usize; Ok(u16::from_le_bytes(self.buf(e.src as u8)[o..o + 2].try_into().unwrap())) }
            Some(_) => Ok(u16::from_le_bytes([self.read8_access::<CPU>(addr)?, self.read8_access::<CPU>(addr + 1)?])),       // straddles a page
            None => { self.last_fault = Some((addr, false)); Err(Fault::Unmapped) }
        }
    }
    fn read32_access<const CPU: bool>(&mut self, addr: u32) -> Result<u32, Fault> {
        if Self::is_periph(addr) {
            if addr & 3 != 0 { self.last_fault = Some((addr, false)); return Err(Fault::Misaligned); }
            return Ok(self.periph_read(addr));
        }
        match self.lookup(addr) {
            Some(e) if e.hi - addr >= 4 => { if CPU { self.price_cached_data(e, addr, 4, false); } let o = e.off as usize + (addr - e.lo) as usize; Ok(u32::from_le_bytes(self.buf(e.src as u8)[o..o + 4].try_into().unwrap())) }
            Some(_) => Ok(u32::from_le_bytes([self.read8_access::<CPU>(addr)?, self.read8_access::<CPU>(addr + 1)?, self.read8_access::<CPU>(addr + 2)?, self.read8_access::<CPU>(addr + 3)?])),
            None if (Self::is_reserved_periph(addr) || Self::is_reserved_data(addr)) && addr & 3 == 0 => Ok(0),
            None => { self.last_fault = Some((addr, false)); Err(Fault::Unmapped) }
        }
    }
    /// A store to the mask ROM (instruction bus 0x4000_0000.., data bus 0x3FF0_0000..) changes
    /// nothing and raises no exception. Not stated in the TRM; inferred from ESP-IDF code that
    /// runs on every ESP32-S3: esp-dsp 1.8.0 (`dsps_fft2r_init_fc32`, still so on its master)
    /// points its FFT table at the ROM's precomputed `dsps_fft2r_w_table_fc32_1024_data`
    /// (0x3FF1_C050 in esp32s3_rev0_rom.elf, through the pointer the ROM linker script places at
    /// 0x3FCE_FFF8) and then rewrites the table in place with `dsps_gen_w_r2_fc32` and
    /// `dsps_bit_rev_fc32_ansi`, values the ROM already holds.
    fn is_mask_rom(e: &TlbEntry) -> bool { e.src == SRC_IROM as u32 || e.src == SRC_DROM as u32 }
    fn write8_access<const CPU: bool>(&mut self, addr: u32, v: u8) -> Result<(), Fault> {
        // a read-modify-write of the register's word (`esp_periph::mmio::subword_load`); the optional
        // PMS alignment interrupt (TRM v1.8 §15.6.6) is not modelled
        if Self::is_periph(addr) { let old = self.periph_read(addr & !3); self.periph_write(addr & !3, esp_periph::mmio::subword_store(old, addr, v as u32, 1)); return Ok(()); }
        match self.lookup(addr) {
            Some(e) if e.writable != 0 => { if CPU { self.price_cached_data(e, addr, 1, true); } let rel = (addr - e.lo) as usize; self.buf_mut(e.src as u8)[e.off as usize + rel] = v; if e.code != 0 { self.bump(e.vbase, rel, 1); } Ok(()) }
            Some(e) if Self::is_mask_rom(&e) => Ok(()),
            _ => { self.last_fault = Some((addr, true)); Err(Fault::Prohibited) }
        }
    }
    fn write16_access<const CPU: bool>(&mut self, addr: u32, v: u16) -> Result<(), Fault> {
        if Self::is_periph(addr) { let old = self.periph_read(addr & !3); self.periph_write(addr & !3, esp_periph::mmio::subword_store(old, addr, v as u32, 2)); return Ok(()); }
        match self.lookup(addr) {
            Some(e) if e.writable != 0 && e.hi - addr >= 2 => { if CPU { self.price_cached_data(e, addr, 2, true); } let rel = (addr - e.lo) as usize; let o = e.off as usize + rel; self.buf_mut(e.src as u8)[o..o + 2].copy_from_slice(&v.to_le_bytes()); if e.code != 0 { self.bump(e.vbase, rel, 2); } Ok(()) }
            Some(e) if e.writable != 0 => { let b = v.to_le_bytes(); self.write8_access::<CPU>(addr, b[0])?; self.write8_access::<CPU>(addr + 1, b[1]) }
            Some(e) if Self::is_mask_rom(&e) => Ok(()),
            _ => { self.last_fault = Some((addr, true)); Err(Fault::Prohibited) }
        }
    }
    fn write32_access<const CPU: bool>(&mut self, addr: u32, v: u32) -> Result<(), Fault> {
        if Self::is_periph(addr) {
            if addr & 3 != 0 { self.last_fault = Some((addr, true)); return Err(Fault::Misaligned); }
            self.periph_write(addr, v); return Ok(());
        }
        match self.lookup(addr) {
            Some(e) if e.writable != 0 && e.hi - addr >= 4 => { if CPU { self.price_cached_data(e, addr, 4, true); } let rel = (addr - e.lo) as usize; let o = e.off as usize + rel; self.buf_mut(e.src as u8)[o..o + 4].copy_from_slice(&v.to_le_bytes()); if e.code != 0 { self.bump(e.vbase, rel, 4); } Ok(()) }
            Some(e) if e.writable != 0 => { let b = v.to_le_bytes(); for i in 0..4 { self.write8_access::<CPU>(addr + i, b[i as usize])?; } Ok(()) }
            Some(e) if Self::is_mask_rom(&e) => Ok(()),
            None if Self::is_reserved_periph(addr) && addr & 3 == 0 => Ok(()),
            _ => { self.last_fault = Some((addr, true)); Err(Fault::Prohibited) }
        }
    }
}

impl Bus for SocBus {
    #[inline]
    fn read8(&mut self, addr: u32) -> Result<u8, Fault> { self.read8_access::<true>(addr) }
    fn read8_unpriced(&mut self, addr: u32) -> Result<u8, Fault> { self.read8_access::<false>(addr) }
    #[inline]
    fn read16(&mut self, addr: u32) -> Result<u16, Fault> { self.read16_access::<true>(addr) }
    fn read16_unpriced(&mut self, addr: u32) -> Result<u16, Fault> { self.read16_access::<false>(addr) }
    #[inline]
    fn read32(&mut self, addr: u32) -> Result<u32, Fault> { self.read32_access::<true>(addr) }
    fn read32_unpriced(&mut self, addr: u32) -> Result<u32, Fault> { self.read32_access::<false>(addr) }
    #[inline]
    fn write8(&mut self, addr: u32, v: u8) -> Result<(), Fault> { self.write8_access::<true>(addr, v) }
    fn write8_unpriced(&mut self, addr: u32, v: u8) -> Result<(), Fault> { self.write8_access::<false>(addr, v) }
    #[inline]
    fn write16(&mut self, addr: u32, v: u16) -> Result<(), Fault> { self.write16_access::<true>(addr, v) }
    fn write16_unpriced(&mut self, addr: u32, v: u16) -> Result<(), Fault> { self.write16_access::<false>(addr, v) }
    #[inline]
    fn write32(&mut self, addr: u32, v: u32) -> Result<(), Fault> { self.write32_access::<true>(addr, v) }
    fn write32_unpriced(&mut self, addr: u32, v: u32) -> Result<(), Fault> { self.write32_access::<false>(addr, v) }
    fn fetch(&mut self, pc: u32) -> Result<[u8; 4], Fault> {
        let Some(e) = self.lookup(pc) else { self.last_fault = Some((pc, false)); return Err(Fault::Unmapped) };
        let o = e.off as usize + (pc - e.lo) as usize;
        let b = self.buf(e.src as u8);
        if let Some(w) = b.get(o..o + 4) { return Ok(w.try_into().unwrap()); }
        // last bytes of a buffer (or of a mapped page): what physical memory has, zero beyond
        let mut r = [0u8; 4];
        for (i, byte) in r.iter_mut().enumerate() { if let Some(x) = b.get(o + i) { *byte = *x; } }
        Ok(r)
    }
    #[inline(always)]
    fn page_versions(&self) -> &[u32] { &self.page_ver }
    /// shell-s2: flash pages change only through `bump`, `note_written`, DMA `bump_run` and
    /// `invalidate_tlb`, which all call `touched` or move the epoch; generated stores need a writable
    /// mapping and flash never has one. The last flash page is left out: the EX180 previous-page rule
    /// lets a generated or DMA store to the first bytes of PSRAM bump it without the bus.
    /// hop-s2b: mask ROM (just below flash) too: it is never mapped writable and changes only through
    /// the same calls; its first page is left out, next to SRAM's last.
    #[inline(always)]
    fn stable_pages(&self) -> (u32, u32, u64) { (self.ver_base[SRC_IROM as usize] + 1, self.ver_base[SRC_PSRAM as usize].saturating_sub(1), self.flash_epoch) }
    fn note_code_page(&mut self, vidx: u32) { self.watch_code_page(vidx); }
    #[inline(always)]
    fn note_pc(&mut self, pc: u32) { self.periph.misc.cur_pc = pc; }
    /// With the cache model on, CPU loads and stores of flash and PSRAM are priced in
    /// `price_cached_data`, so generated code must reach them through the accessors.
    fn priced_sources(&self) -> Option<u32> { Some(if self.approximate_cache.is_some() { 1 << SRC_FLASH | 1 << SRC_PSRAM } else { 0 }) }
    /// Native code asks `priced_sources` and sends priced mappings to the accessors; the WASM
    /// backend does not, so it gets no direct access while the cache model prices data.
    fn fast_mem(&mut self) -> Option<FastMem> {
        if cfg!(target_arch = "wasm32") && self.approximate_cache.is_some() && !self.approximate_cache_fast_internal { return None; }
        Some(FastMem { tlb: self.tlb.as_ptr(), page_ver: self.page_ver.as_mut_ptr() })
    }
    fn read_bulk(&mut self, addr: u32, out: &mut [u8]) -> bool {
        // Only a range inside one mapped entry with no peripheral behind it: exactly what the
        // per-word reads would return, without their per-word lookups or fault reporting.
        if Self::is_periph(addr) { return false; }
        let Some(e) = self.lookup(addr) else { return false };
        // Packed PIE falls back to its four word reads when external-cache timing
        // is enabled, so fills, hits and queued service are accounted for normally.
        if self.approximate_cache.is_some() && matches!(e.src as u8, SRC_FLASH | SRC_PSRAM) { return false; }
        if u64::from(addr) + out.len() as u64 > u64::from(e.hi) { return false; }
        let o = e.off as usize + (addr - e.lo) as usize;
        match self.buf(e.src as u8).get(o..o + out.len()) { Some(bytes) => { out.copy_from_slice(bytes); true } None => false }
    }
    fn take_timing_penalty(&mut self) -> u32 { self.take_approximate_cache_penalty() }
    fn timing_penalty_view(&mut self) -> emu_core::bus::PenaltyView {
        emu_core::bus::PenaltyView::At(&self.approximate_cache_pending)
    }
    #[inline(always)]
    /// The cache model's pending stall is visible to linked code (`timing_penalty_view`); only a
    /// miss that asks the block to yield needs the machine.
    fn chain_allowed(&self) -> bool { !self.block_break() && !self.periph.rtc.sw_reset }
    fn add_timing_penalty(&mut self, cycles: u32) {
        self.approximate_cache_pending = self.approximate_cache_pending.saturating_add(cycles);
    }
    fn fast_cache(&mut self) -> Option<emu_core::bus::FastCache> {
        if self.approximate_cache_inline { self.approximate_cache.as_mut().and_then(|c| c.inline_view()) } else { None }
    }
    fn begin_timing_batch(&mut self, core: usize, now: u64) {
        self.cache_resource.core = core.min(1);
        self.cache_resource.cursor = now;
    }
    #[inline(always)]
    fn block_break(&self) -> bool { self.irq_dirty || (self.approximate_cache_yield_miss && self.approximate_cache_pending != 0) }
    #[inline(always)]
    fn defer_armed(&self) -> bool { self.defer_mmio }
    #[inline(always)]
    fn defer_access(&mut self, addr: u32) -> bool {
        // PIE ld.qr/st.qr add [-128,112] before accessing memory; MAC16 loads
        // add +/-4. Their conservative AR scan must also catch boundary crossings.
        if self.defer_mmio && (PERIPH_BASE - 128..PERIPH_END + 128).contains(&addr) {
            self.mmio_deferred = true; true
        } else { false }
    }
    #[inline(always)]
    fn deferred(&self) -> bool { self.mmio_deferred }
    fn code_page(&mut self, pc: u32) -> u32 {
        match self.lookup(pc) { Some(e) => e.vbase + ((pc - e.lo) >> VPAGE_SHIFT), None => self.page_ver.len() as u32 - 1 }
    }
    /// Returns 1 when interrupt inputs may have changed. Device time can advance
    /// without requesting a full interrupt-source scan.
    /// `cycles` are CPU cycles: at a CPU clock below 240 MHz each takes more time.
    fn tick(&mut self, cycles: u32) -> u32 {
        let time = self.cpu_clock.time_of(cycles);
        self.cycles += time;
        self.tick_pending = self.tick_pending.saturating_add(time.min(u32::MAX as u64) as u32);
        if self.tick_pending < self.tick_budget && !self.eager { return 0; }
        self.flush_ticks();
        u32::from(self.irq_dirty)
    }
}

impl SocBus {
    fn cadence_active(&self) -> bool {
        let p = &self.periph;
        p.i2s0.tx_running() || p.i2s1.tx_running() || p.i2s0.rx_running() || p.i2s1.rx_running()
            || p.lcd_cam.cam_active() || p.lcd_cam.lcd_running() || p.lcd_cam.i80_busy()
            // EX157: a running GDMA IN channel is passive. Its only producers are the camera
            // (capture or VSYNC enabled), AES (due at once) and mem-to-mem (needs the OUT side running),
            // all listed here or a deadline, so an armed-but-idle receive channel does not hold the cadence.
            || p.gdma.out.iter().any(|c| c.running)
            || p.wifi.air.has_ap() || p.wifi.air.net().is_some() || !p.wifi.tx_pending.is_empty() || !p.wifi.tx_completing.is_empty()
            || p.spi2.has_pending_transfer() || p.spi2.dma_tx_pending.is_some()
            || p.spi3.has_pending_transfer() || p.spi3.dma_tx_pending.is_some()
            || p.rmt.ch.iter().any(|c| c.running) || !p.rmt.done.is_empty()
            || !p.gpio.changes.is_empty() || !p.gpio.input_changes.is_empty()
            || p.rtc.ram.read(0x98) & (1 << 31) != 0
    }

    /// Refresh the cached deadline after host-side device configuration changes.
    /// Pending elapsed cycles are retained and count toward the new threshold.
    pub fn refresh_tick_budget(&mut self) {
        let asleep = self.periph.sleep.asleep;
        self.cadence = !asleep && self.cadence_active();
        let cap = if asleep { ASLEEP_TICK_DEFER } else if self.cadence { MAX_TICK_DEFER } else { QUIET_TICK_DEFER };
        // from the last delivery to a bus cycle
        let (pending, now) = (u64::from(self.tick_pending), self.cycles);
        let to = |deadline: u64| pending.saturating_add(deadline.saturating_sub(now));
        let mut until = match self.periph.cycles_until_timer() { u32::MAX => u64::MAX, cycles => u64::from(cycles) };
        if let Some(deadline) = self.board.next_deadline() { until = until.min(to(deadline)); }
        // asleep, everything but the RTC domain and the board stands still, what was due included
        if !asleep {
            for (deadline, _) in self.spi_scheduled.iter().flatten() { until = until.min(to(*deadline)); }
            if let Some(deadline) = self.periph.lcd_cam.i80_until { until = until.min(to(deadline)); }
            // AES and SHA take all of their data at the next delivery
            if self.periph.aes.dma_pending || self.periph.sha.dma_pending { until = 0; }
            // the idle time that ends a UHCI packet
            let u = &self.periph.uhci_rx;
            if u.open { until = until.min(to(u.last_cycle.saturating_add(u.idle_cycles))); }
        }
        self.event_in = until.max(1);
        self.tick_budget = self.event_in.min(u64::from(cap)) as u32;
    }

    /// Deliver the deferred cycles to the device models now.
    pub fn flush_ticks(&mut self) {
        if !self.deliver_ticks() { return; }
        self.refresh_tick_budget();
    }
    /// `flush_ticks` for a caller that derives the next deadline itself afterwards: whether any
    /// time had been collected.
    fn deliver_ticks(&mut self) -> bool {
        let c = std::mem::take(&mut self.tick_pending);
        if c == 0 { return false; }
        self.tick_impl(c);
        true
    }

    /// Tell the board which pins carry which PWM signal, where that changed.
    pub(crate) fn deliver_pwm(&mut self) {
        let p = &self.periph;
        self.pwm.deliver(self.cycles, &mut *self.board, |pin| p.pwm_output(pin));
    }

    fn tick_impl(&mut self, cycles: u32) -> u32 {
        // Reads may flush before the periodic backstop. Refresh for either edge
        // of a clocked source, without breaking every block that polls MMIO.
        self.irq_dirty |= self.periph.tick(cycles as u64);
        if self.periph.sleep.asleep {
            // the digital part stands still; what happens on the pads can wake it
            if self.board_edges { self.irq_dirty |= esp_soc::gpio::deliver_board_inputs(&mut *self.board, &mut self.periph.gpio, &mut self.gpio_events, self.cycles); } else { self.board.advance_to(self.cycles); }
            if !self.periph.gpio.changes.is_empty() { self.flush_gpio_changes(); }
            return 0;
        }
        // a duty written earlier takes effect at the timer's overflow
        let p = &self.periph;
        self.pwm.deliver_if_latched(p.ledc.latched, self.cycles, &mut *self.board, |pin| p.pwm_output(pin));
        if self.uart_pins {
            for input in self.board.uart_rx(self.cycles) {
                self.periph.uart_pin_input(&input);
                self.irq_dirty = true;
            }
            self.uhci_step();
        }
        if self.board_edges { self.irq_dirty |= esp_soc::gpio::deliver_board_inputs(&mut *self.board, &mut self.periph.gpio, &mut self.gpio_events, self.cycles); }
        for host in [2, 3] { self.complete_spi_dma(host); self.deliver_spi_transfer(host); }
        self.dma_i2s_step(cycles as u64);
        self.dma_cam_step(cycles as u64);
        self.dma_lcd_step(cycles as u64);
        if self.periph.lcd_cam.i80_busy() { self.lcd_i80_step(); }
        self.dma_rmt_step();
        self.dma_m2m_step();
        if !self.periph.wifi.tx_pending.is_empty() { self.wifi_tx_step(); }
        if !self.periph.wifi.tx_completing.is_empty() { self.wifi_tx_complete(); }
        if self.periph.aes.dma_pending { self.aes_dma_step(); }
        if self.periph.sha.dma_pending { self.sha_dma_step(); }
        if self.periph.usb_otg.frames_due > 0 { self.usb_frames(); }
        if self.periph.ble_lc.enabled() {
            // the link controller reads its event and control structures from exchange memory
            let asserted = esp_periph::Device::irq_sources(&self.periph.ble_lc);
            self.periph.ble_lc.service(&mut self.sram, &mut self.periph.wifi.air);
            self.irq_dirty |= esp_periph::Device::irq_sources(&self.periph.ble_lc) != asserted;
            esp_periph::Dispatch::refresh_optional(&mut self.periph, 0x31);
            let cycles = esp_soc::SocBus::cycles(self);
            self.ble.air_host_step(&mut self.periph.wifi.air, cycles, crate::periph::CPU_HZ);
        }
        if self.periph.wifi.air.has_ap() { self.wifi_air_step(); }
        // the S3 runs its network even without an access point (the C3 and C6 only with one); nothing
        // reaches it then, but the host sockets are still read
        if self.periph.wifi.air.net().is_some() { let now_us = self.now_us(); self.periph.wifi.air.advance_to(now_us); }
        if !self.periph.gpio.changes.is_empty() { self.flush_gpio_changes(); }
        for host in [2, 3] { self.deliver_spi_transfer(host); }
        if !self.periph.rmt.done.is_empty() {
            for (ch, bits) in std::mem::take(&mut self.periph.rmt.done) {
                let pin = self.periph.gpio.pin_for_signal(RMT_SIG_OUT0 + ch as u32).unwrap_or(u8::MAX);
                self.board.rmt_frame(pin, &bits);
            }
            self.irq_dirty = true;
        }
        0
    }
}
#[cfg(test)]
#[path = "bus/cache_tests.rs"]
mod cache_tests;
#[cfg(test)]
#[path = "bus/tests.rs"]
mod gp_spi_board_tests;
#[cfg(test)]
#[path = "bus/dma_tests.rs"]
mod dma_tests;

#[cfg(test)]
#[path = "bus/memory_origin_tests.rs"]
mod memory_origin_regressions;

#[path = "bus/pins.rs"]
mod pins;

/// GP-SPI2 is 0, GP-SPI3 1: the index of per-host state, and the GDMA peripheral number
/// (GDMA_PERI_IN/OUT_SEL: 0 = SPI2, 1 = SPI3).
pub(crate) fn spi_host_index(host: u8) -> usize { (host as usize).saturating_sub(2).min(1) }

/// Memory as the SD host's IDMAC reaches it.
struct SdmmcMemory<'a>(&'a mut SocBus);
impl esp_periph::sdmmc::DmaMemory for SdmmcMemory<'_> {
    fn read(&mut self, addr: u32, buf: &mut [u8]) -> bool {
        for (i, b) in buf.iter_mut().enumerate() { match self.0.read8_unpriced(addr.wrapping_add(i as u32)) { Ok(v) => *b = v, Err(_) => return false } }
        true
    }
    fn write(&mut self, addr: u32, data: &[u8]) -> bool {
        // DMA buffers are memory, never MMIO
        let end = addr.wrapping_add(data.len().saturating_sub(1) as u32);
        !SocBus::is_periph(addr) && !SocBus::is_periph(end) && data.iter().enumerate().all(|(i, &b)| self.0.write8_unpriced(addr.wrapping_add(i as u32), b).is_ok())
    }
}
