//! Classic ESP32 memory map and the device plumbing behind it.
//!
//! | range                     | what                                                        |
//! | ------------------------- | ----------------------------------------------------------- |
//! | 0x3F40_0000..0x3F80_0000  | flash, data bus (MMU entries 0..63, 64 KiB pages)           |
//! | 0x3F80_0000..0x3FC0_0000  | PSRAM (MMU entries 1152.., 32 KiB pages)                    |
//! | 0x3FF0_0000..0x3FF8_0000  | peripherals (also at 0x6000_0000 = 0x3FF4_0000)             |
//! | 0x3FF8_0000..0x3FF8_2000  | RTC fast memory, data bus                                   |
//! | 0x3FF9_0000..0x3FFA_0000  | mask ROM 1: the top 64 KiB of the mask ROM, on the data bus |
//! | 0x3FFA_E000..0x4000_0000  | internal SRAM 2 and 1 (data)                                |
//! | 0x4000_0000..0x4007_0000  | mask ROM 0 (448 KiB with the part ROM 1 aliases)            |
//! | 0x4007_0000..0x400C_0000  | internal SRAM 0 and the instruction side of SRAM 1          |
//! | 0x400C_0000..0x400C_2000  | RTC fast memory, instruction bus                            |
//! | 0x400C_2000..0x40C0_0000  | flash, instruction bus (MMU entries 64.. from 0x4000_0000)  |
//! | 0x5000_0000..0x5000_2000  | RTC slow memory                                             |
//!
//! Each CPU has its own MMU table (0x3FF1_0000 PRO, 0x3FF1_2000 APP); firmware keeps them in
//! step, and the PRO table is the one consulted. Cache enable bits are not modelled: a mapped
//! page reads from the flash array directly.
//!
//! Device time is lazy, as in the other chips of `esp-soc`: CPU cycles accumulate and reach
//! the device models when a timer is due, a register is touched, or a backstop expires.
use crate::periph::{Peripherals, CPU_HZ, DMA_ADDR_BASE, PERIPH_BASE, PERIPH_END};
use crate::{i2s, periph};
use emu_core::bus::{tlb_index, Bus, FastMem, Fault, TlbEntry, PREV_PAGE_BYTES, TLB_ENTRIES};
use esp_periph::{DirtyMem, WriteEffect};
use esp_soc::board::{Board, SpiPins, SpiTransfer};
use world::{Air, RxMeta, RxView, TxVector};

pub const DROM_LOW: u32 = 0x3F40_0000;
pub const DROM_HIGH: u32 = 0x3F80_0000;
pub const EXTRAM_LOW: u32 = 0x3F80_0000;
pub const EXTRAM_HIGH: u32 = 0x3FC0_0000;
pub const RTC_FAST_D: u32 = 0x3FF8_0000;
pub const ROM1_LOW: u32 = 0x3FF9_0000;
pub const ROM1_HIGH: u32 = 0x3FFA_0000;
pub const DRAM_LOW: u32 = 0x3FFA_E000;
pub const DRAM_HIGH: u32 = 0x4000_0000;
pub const ROM0_LOW: u32 = 0x4000_0000;
pub const ROM0_HIGH: u32 = 0x4007_0000;
/// ROM 1 is the last 64 KiB of the same mask ROM, seen from the data bus.
pub const ROM1_IN_ROM0: u32 = 0x6_0000;
pub const IRAM_LOW: u32 = 0x4007_0000;
pub const IRAM_HIGH: u32 = 0x400C_0000;
pub const RTC_FAST_I: u32 = 0x400C_0000;
pub const IROM_LOW: u32 = 0x400C_2000;
pub const IROM_HIGH: u32 = 0x40C0_0000;
pub const RTC_SLOW_LOW: u32 = 0x5000_0000;
pub const RTC_SIZE: u32 = 0x2000;
pub const AHB_LOW: u32 = 0x6000_0000;
pub const AHB_HIGH: u32 = 0x6004_0000;
pub const MMU_TABLE: u32 = 0x3FF1_0000;
pub const MMU_ENTRIES: usize = 2048;
pub const MMU_INVALID: u32 = 0x100;
/// First MMU entry of the PSRAM window.
pub const MMU_PSRAM_FIRST: usize = 1152;
pub const FLASH_PAGE: u32 = 0x1_0000;
pub const PSRAM_PAGE: u32 = 0x8000;

/// Buffer identifiers for resolved addresses. Flash and PSRAM are adjacent: a remap bumps both.
pub const SRC_DRAM: u8 = 0; pub const SRC_IRAM: u8 = 1; pub const SRC_ROM0: u8 = 2; pub const SRC_FLASH: u8 = 3;
pub const SRC_PSRAM: u8 = 4; pub const SRC_ROM1: u8 = 5; pub const SRC_RTC_FAST: u8 = 6; pub const SRC_RTC_SLOW: u8 = 7;

const VPAGE_SHIFT: usize = emu_core::bus::VPAGE_SHIFT as usize;
const VPAGE_MASK: usize = (1 << VPAGE_SHIFT) - 1;
/// Longest time device work may be put off while something paces itself on device time.
const MAX_TICK_DEFER: u32 = 256;
/// The same while every device is quiet.
const QUIET_TICK_DEFER: u32 = 32768;
/// Asleep nothing runs but the RTC domain, whose timer names its own deadline: 1 ms for the rest.
const ASLEEP_TICK_DEFER: u32 = 240_000;

#[derive(emu_snap::Snap)]
pub struct SocBus {
    pub dram: Vec<u8>,
    pub iram: Vec<u8>,
    pub rom0: Vec<u8>,
    /// unused: ROM 1 lives in `rom0`; the slot keeps the buffer numbering
    pub rom1: Vec<u8>,
    pub rtc_fast: Vec<u8>,
    pub rtc_slow: Vec<u8>,
    pub flash: Vec<u8>,
    pub psram: Vec<u8>,
    /// cache MMU tables, PRO then APP
    pub mmu: [Vec<u32>; 2],
    pub periph: Peripherals,
    pub board: Board,
    /// emulated time at 240 MHz (`Soc::CPU_HZ`), whatever the CPU clock is
    pub cycles: u64,
    /// the CPU clock the firmware selected, against `cycles`
    pub cpu_clock: esp_soc::cpu_clock::CpuClock,
    pub last_fault: Option<(u32, bool)>,
    /// set by anything that may have moved an interrupt line: the CPU's inputs are re-derived before the next instruction
    pub irq_dirty: bool,
    pub gpio_events: Option<Vec<(u64, u8, bool)>>,
    pub debug: esp_soc::DebugFlags,
    #[snap(with = "emu_core::bus::snap_tlb")]
    tlb: Vec<TlbEntry>,
    /// one version counter per 256 bytes of every buffer, for the CPU's decode and block caches
    page_ver: Vec<u32>,
    ver_base: [u32; 8],
    /// per 64 KiB of version index space: some decoded code depends on a page in it
    code_blk: Vec<u8>,
    tick_pending: u32,
    tick_budget: u32,
    /// `M5EMU_EAGER_DEVICES`: device time is delivered at every round, as `esp_soc::devtime` does
    #[snap(skip)]
    eager: bool,
    board_edges: bool,
    /// (output enable of pins in plain GPIO mode, output latch) as last shown to the board
    gpio_drive: (u64, u64),
    /// the model of the cache in front of flash and PSRAM, when memory timing is on
    pub ext_cache: Option<crate::cache::ExtCache>,
    /// cycles the CPU stalled on that cache since the machine last collected them
    timing_penalty: u32,
    /// the PWM signal each pin carries, as last told to the board
    pwm: [Option<(f64, f64)>; 40],
    /// frames on the line to each I2S receiver from a transmitter of the chip (`i2s_loop`)
    i2s_line: [std::collections::VecDeque<[i16; 2]>; 2],
    /// LEDC duty updates the board has been told of
    ledc_latched: u64,
    /// the board's speaker pin, and the sound made on it
    pub speaker: esp_soc::pinaudio::PinSpeaker,
    /// audio the host has not collected yet is bounded to this many samples
    pub audio_keep: usize,
    /// the phone's GATT client (`ble connect|discover|read ...`): the world's central connects to
    /// the chip's own controller on the air
    pub air_host: esp_soc::ble::peer::AirHost,
}

impl SocBus {
    pub fn new(flash_size: usize, psram_size: usize, mac: [u8; 6]) -> Self {
        let mut b = SocBus {
            dram: vec![0; (DRAM_HIGH - DRAM_LOW) as usize], iram: vec![0; (IRAM_HIGH - IRAM_LOW) as usize], rom0: vec![0; (ROM0_HIGH - ROM0_LOW) as usize],
            rom1: Vec::new(), rtc_fast: vec![0; RTC_SIZE as usize], rtc_slow: vec![0; RTC_SIZE as usize],
            flash: vec![0xff; flash_size], psram: vec![0; psram_size], mmu: [vec![MMU_INVALID; MMU_ENTRIES], vec![MMU_INVALID; MMU_ENTRIES]],
            periph: Peripherals::new(mac), board: Box::new(esp_soc::NoBoard), cycles: 0, cpu_clock: esp_soc::cpu_clock::CpuClock::new(CPU_HZ), last_fault: None, irq_dirty: false, gpio_events: None, debug: Default::default(),
            tlb: vec![TlbEntry::EMPTY; TLB_ENTRIES], page_ver: Vec::new(), ver_base: [0; 8], code_blk: Vec::new(), tick_pending: 0, tick_budget: 0, eager: std::env::var_os("M5EMU_EAGER_DEVICES").is_some(), board_edges: false, gpio_drive: (0, 0), ext_cache: None, timing_penalty: 0, pwm: [None; 40], ledc_latched: 0, i2s_line: Default::default(), speaker: esp_soc::pinaudio::PinSpeaker::new(CPU_HZ),
            audio_keep: 48_000 * 2 * 60, air_host: Default::default(),
        };
        b.set_flash_jedec();
        b.rebuild_page_table();
        b.refresh_cpu_clock();              // the crystal, as the clock registers leave reset
        b
    }

    /// The flash chip's JEDEC capacity byte follows the array size.
    pub(crate) fn set_flash_jedec(&mut self) {
        let cap = self.flash.len().max(1).trailing_zeros() as u8;
        self.periph.spi[0].jedec[2] = cap; self.periph.spi[1].jedec[2] = cap;
    }

    /// Put a board on the pins: its I2C devices, the levels it drives.
    pub fn set_board(&mut self, board: Board) {
        self.board = board;
        for bus in &mut self.periph.i2c { bus.clear_devices(); }
        self.attach_board_devices();
    }
    pub fn attach_board_devices(&mut self) {
        self.board.set_time_base(crate::periph::CPU_HZ);    // the board counts time in this bus's cycles
        self.board_edges = self.board.uses_gpio_edges();
        self.speaker.attach(&*self.board);
        for (bus, address, device) in self.board.i2c_devices() {
            if let Some(i2c) = self.periph.i2c.get_mut(bus as usize) { i2c.attach(address, device); }
        }
        self.irq_dirty |= { let (up, down) = self.board.board_pulls(); self.periph.gpio.g.set_board_pulls(up, down) };
        for (pin, level) in self.board.input_levels() { self.irq_dirty |= self.periph.gpio.g.set_input(pin, level); }
        self.refresh_tick_budget();
    }

    /// Size the version table to the buffers. Call after replacing `flash` or `psram`.
    pub fn rebuild_page_table(&mut self) {
        let sizes = [self.dram.len(), self.iram.len(), self.rom0.len(), self.flash.len(), self.psram.len(), self.rom1.len(), self.rtc_fast.len(), self.rtc_slow.len()];
        let mut base = 0u32;
        for (i, n) in sizes.iter().enumerate() { self.ver_base[i] = base; base += ((n + VPAGE_MASK) >> VPAGE_SHIFT) as u32; }
        self.page_ver = vec![0; base as usize + 1];
        self.code_blk.resize((self.page_ver.len() >> 8) + 2, 0);
        self.invalidate_tlb();
    }

    #[inline(always)]
    fn blk_watched(&self, p: u32) -> bool { self.code_blk.get((p >> 8) as usize).copied().unwrap_or(1) != 0 }

    /// Forget every cached mapping; whatever was decoded through the flash or PSRAM windows is stale.
    pub fn invalidate_tlb(&mut self) {
        for e in self.tlb.iter_mut() { *e = TlbEntry::EMPTY; }
        let (a, b) = (self.ver_base[SRC_FLASH as usize] as usize, self.ver_base[SRC_ROM1 as usize] as usize);
        for v in &mut self.page_ver[a..b] { *v = v.wrapping_add(1); }
    }

    #[inline(always)]
    fn buf(&self, src: u8) -> &Vec<u8> {
        match src { SRC_DRAM => &self.dram, SRC_IRAM => &self.iram, SRC_ROM0 => &self.rom0, SRC_FLASH => &self.flash, SRC_PSRAM => &self.psram,
                    SRC_ROM1 => &self.rom1, SRC_RTC_FAST => &self.rtc_fast, _ => &self.rtc_slow }
    }
    #[inline(always)]
    fn buf_mut(&mut self, src: u8) -> &mut Vec<u8> {
        match src { SRC_DRAM => &mut self.dram, SRC_IRAM => &mut self.iram, SRC_ROM0 => &mut self.rom0, SRC_FLASH => &mut self.flash, SRC_PSRAM => &mut self.psram,
                    SRC_ROM1 => &mut self.rom1, SRC_RTC_FAST => &mut self.rtc_fast, _ => &mut self.rtc_slow }
    }

    /// `lookup` for a load or store of the CPU: an access to flash or PSRAM goes through the
    /// cache model, and what it costs is collected for the machine.
    #[inline(always)]
    fn lookup_priced(&mut self, addr: u32, write: bool) -> Option<TlbEntry> {
        let e = self.lookup(addr)?;
        if (e.src == SRC_FLASH as u32 || e.src == SRC_PSRAM as u32) && self.ext_cache.is_some() { self.price_external(&e, addr, write); }
        Some(e)
    }
    #[cold]
    #[inline(never)]
    fn price_external(&mut self, e: &TlbEntry, addr: u32, write: bool) {
        let (ctrl, clock, mhz) = (self.periph.spi[0].regs.read(0x08), self.periph.spi[0].regs.read(0x18), self.cpu_clock.mhz());
        let Some(cache) = &mut self.ext_cache else { return };
        let cost = cache.access(e.src == SRC_PSRAM as u32, e.off + (addr - e.lo), write, || crate::cache::Prices::from_registers(ctrl, clock, mhz));
        self.timing_penalty = self.timing_penalty.saturating_add(cost);
    }

    #[inline(always)]
    fn lookup(&mut self, addr: u32) -> Option<TlbEntry> {
        let e = self.tlb[tlb_index(addr)];
        if addr >= e.lo && addr < e.hi { Some(e) } else { self.tlb_fill(addr) }
    }

    /// Walk the address map for the 64 KiB page holding `addr` and remember the mapping.
    fn tlb_fill(&mut self, addr: u32) -> Option<TlbEntry> {
        let page = addr & !0xffff;
        let entry = |lo: u32, hi: u32, off: u32, src: u8, w: bool| TlbEntry { lo, hi, base: std::ptr::null_mut(), off, vbase: 0, src: src as u32, writable: w as u16, code: 1,
                                                                                #[cfg(target_arch = "wasm32")] span: 0 };
        // a fixed region [lo, hi) backed by `src` from offset 0, clipped to this 64 KiB page
        let region = |lo: u32, hi: u32, src: u8, w: bool| { let lo_ = page.max(lo); let hi_ = page.saturating_add(0x1_0000).min(hi); entry(lo_, hi_, lo_ - lo, src, w) };
        let mut e = match addr {
            DRAM_LOW..=0x3FFF_FFFF => region(DRAM_LOW, DRAM_HIGH, SRC_DRAM, true),
            ROM0_LOW..=0x4006_FFFF => region(ROM0_LOW, ROM0_HIGH, SRC_ROM0, false),
            IRAM_LOW..=0x400B_FFFF => region(IRAM_LOW, IRAM_HIGH, SRC_IRAM, true),
            ROM1_LOW..=0x3FF9_FFFF => { let mut e = region(ROM1_LOW, ROM1_HIGH, SRC_ROM0, false); e.off += ROM1_IN_ROM0; e }
            RTC_FAST_D..=0x3FF8_1FFF => region(RTC_FAST_D, RTC_FAST_D + RTC_SIZE, SRC_RTC_FAST, true),
            RTC_FAST_I..=0x400C_1FFF => region(RTC_FAST_I, RTC_FAST_I + RTC_SIZE, SRC_RTC_FAST, true),
            RTC_SLOW_LOW..=0x5000_1FFF => region(RTC_SLOW_LOW, RTC_SLOW_LOW + RTC_SIZE, SRC_RTC_SLOW, true),
            DROM_LOW..=0x3F7F_FFFF | IROM_LOW..=0x40BF_FFFF => {
                let index = if addr < DROM_HIGH { ((addr - DROM_LOW) >> 16) as usize } else { 64 + ((addr - ROM0_LOW) >> 16) as usize };
                let m = self.mmu[0][index];
                if m & MMU_INVALID != 0 { return None; }
                let off = (m & 0xff) * FLASH_PAGE;
                if (off + FLASH_PAGE) as usize > self.flash.len() { return None; }
                // the page that starts at 0x400C_0000 begins with RTC fast memory
                let lo = page.max(if addr >= IROM_LOW { IROM_LOW } else { DROM_LOW });
                entry(lo, page + 0x1_0000, off + (lo - page), SRC_FLASH, false)
            }
            EXTRAM_LOW..=0x3FBF_FFFF => {
                let lo = addr & !(PSRAM_PAGE - 1);
                let m = self.mmu[0][MMU_PSRAM_FIRST + ((addr - EXTRAM_LOW) / PSRAM_PAGE) as usize];
                if m & MMU_INVALID != 0 { return None; }
                let off = (m & 0xff) * PSRAM_PAGE;
                if (off + PSRAM_PAGE) as usize > self.psram.len() { return None; }
                entry(lo, lo + PSRAM_PAGE, off, SRC_PSRAM, true)
            }
            _ => return None,
        };
        e.vbase = self.ver_base[e.src as usize] + (e.off as usize >> VPAGE_SHIFT) as u32;
        e.code = (self.blk_watched(e.vbase) || self.blk_watched(e.vbase + ((e.hi - e.lo - 1) >> VPAGE_SHIFT))) as u16;
        let off = e.off as usize;
        e.base = self.buf_mut(e.src as u8).as_mut_ptr().wrapping_add(off);
        let e = e.with_span();
        self.tlb[tlb_index(addr)] = e;
        Some(e)
    }

    /// `len` bytes at `off` of the page group starting at `vbase` changed (a guest store
    /// through a mapping that decoded code depends on).
    #[inline(always)]
    fn bump(&mut self, vbase: u32, off: usize, len: usize) {
        let p = vbase as usize + (off >> VPAGE_SHIFT);
        self.page_ver[p] = self.page_ver[p].wrapping_add(1);
        let last = vbase as usize + ((off + len - 1) >> VPAGE_SHIFT);
        if last != p { self.page_ver[last] = self.page_ver[last].wrapping_add(1); }
        if off & VPAGE_MASK < PREV_PAGE_BYTES as usize && p > 0 { self.page_ver[p - 1] = self.page_ver[p - 1].wrapping_add(1); }
    }
    fn watch_code_page(&mut self, vidx: u32) {
        let mut changed = false;
        for p in [vidx.saturating_sub(1), vidx, vidx.saturating_add(1)] {
            if let Some(f) = self.code_blk.get_mut((p >> 8) as usize) { if *f == 0 { *f = 1; changed = true; } }
        }
        if changed { for e in self.tlb.iter_mut() { *e = TlbEntry::EMPTY; } }
    }
    /// Record a write done behind the CPU's back (loaders, the flash controller, DMA).
    pub fn note_written(&mut self, src: u8, off: usize, len: usize) {
        if len == 0 { return; }
        let vbase = self.ver_base[src as usize] as usize;
        let (first, last) = (off >> VPAGE_SHIFT, (off + len - 1) >> VPAGE_SHIFT);
        for p in first..=last { if let Some(v) = self.page_ver.get_mut(vbase + p) { *v = v.wrapping_add(1); } }
        if off & VPAGE_MASK < PREV_PAGE_BYTES as usize && first > 0 { let i = vbase + first - 1; self.page_ver[i] = self.page_ver[i].wrapping_add(1); }
    }

    pub fn load_bytes(&mut self, addr: u32, data: &[u8]) -> Result<(), String> {
        let mut done = 0usize;
        while done < data.len() {
            let a = addr.wrapping_add(done as u32);
            let Some(e) = self.lookup(a) else { return Err(format!("load: address {:#010x} not mapped", a)) };
            let n = ((e.hi - a) as usize).min(data.len() - done);
            let o = e.off as usize + (a - e.lo) as usize;
            self.buf_mut(e.src as u8)[o..o + n].copy_from_slice(&data[done..done + n]);
            self.note_written(e.src as u8, o, n);
            done += n;
        }
        Ok(())
    }

    // ---------------------------------------------------------------- guest memory for DMA
    /// `len` bytes of guest memory at `addr`, zero where nothing is mapped.
    pub fn guest_read(&mut self, addr: u32, len: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(len);
        while out.len() < len {
            let a = addr.wrapping_add(out.len() as u32);
            match self.lookup(a) {
                Some(e) => { let n = ((e.hi - a) as usize).min(len - out.len()); let o = e.off as usize + (a - e.lo) as usize; out.extend_from_slice(&self.buf(e.src as u8)[o..o + n]); }
                None => out.push(0),
            }
        }
        out
    }
    /// Store `data` at `addr`; bytes with nowhere writable to go are dropped.
    pub fn guest_write(&mut self, addr: u32, data: &[u8]) {
        let mut done = 0usize;
        while done < data.len() {
            let a = addr.wrapping_add(done as u32);
            match self.lookup(a) {
                Some(e) if e.writable != 0 => {
                    let n = ((e.hi - a) as usize).min(data.len() - done);
                    let o = e.off as usize + (a - e.lo) as usize;
                    self.buf_mut(e.src as u8)[o..o + n].copy_from_slice(&data[done..done + n]);
                    self.note_written(e.src as u8, o, n);
                    done += n;
                }
                _ => done += 1,
            }
        }
    }
    fn word(&mut self, addr: u32) -> u32 { self.read32(addr).unwrap_or(0) }
    /// The bytes a chain of DMA descriptors (`size:12 length:12 _:6 eof:1 owner:1`, buffer,
    /// next) holds, up to `limit`.
    pub fn dma_gather(&mut self, mut desc: u32, limit: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(limit);
        for _ in 0..4096 {
            if desc == 0 || out.len() >= limit { break; }
            let (dw0, buf, next) = (self.word(desc), self.word(desc.wrapping_add(4)), self.word(desc.wrapping_add(8)));
            let n = (((dw0 >> 12) & 0xfff) as usize).min(limit - out.len());
            out.extend(self.guest_read(buf, n));
            if dw0 & (1 << 30) != 0 { break; }
            desc = next;
        }
        out
    }
    /// Fill a chain of receive descriptors with `data`: each takes up to its size, records the
    /// length, is handed back to software (owner cleared), and the last one carries EOF.
    pub fn dma_scatter(&mut self, mut desc: u32, data: &[u8]) {
        let mut done = 0usize;
        for _ in 0..4096 {
            if desc == 0 || done >= data.len() { break; }
            let (dw0, buf, next) = (self.word(desc), self.word(desc.wrapping_add(4)), self.word(desc.wrapping_add(8)));
            let n = ((dw0 & 0xfff) as usize).min(data.len() - done);
            self.guest_write(buf, &data[done..done + n]);
            done += n;
            let last = done >= data.len() || next == 0;
            let _ = self.write32(desc, (dw0 & 0xfff) | ((n as u32) << 12) | if last { 1 << 30 } else { 0 });
            desc = next;
        }
    }

    // ---------------------------------------------------------------- peripherals
    #[inline]
    fn periph_addr(addr: u32) -> Option<u32> {
        if (PERIPH_BASE..PERIPH_END).contains(&addr) { Some(addr) }
        else if (AHB_LOW..AHB_HIGH).contains(&addr) { Some(addr - AHB_LOW + 0x3FF4_0000) }
        else { None }
    }

    fn deliver_board_inputs(&mut self) {
        self.irq_dirty |= esp_soc::gpio::deliver_board_inputs(&mut *self.board, &mut self.periph.gpio.g, &mut self.gpio_events, self.cycles);
    }
    /// Tell the board which pins carry which PWM signal, when that changed.
    fn deliver_pwm(&mut self) {
        for pin in 0..40u8 {
            let sel = self.periph.gpio.g.func_out_sel[pin as usize];
            let enabled = self.periph.gpio.g.enable & (1u64 << pin) != 0 || sel & (1 << 10) != 0;
            let mut signal = if enabled { self.periph.ledc.output(sel & 0x1ff) } else { None };
            if sel & (1 << 9) != 0 { signal = signal.map(|(hz, duty)| (hz, 1.0 - duty)); }
            // the motor-control PWM unit (its model applies the matrix inversion itself)
            if signal.is_none() && enabled { signal = self.periph.mcpwm.iter().find_map(|m| m.output(&self.periph.gpio.g, pin)).map(|(hz, duty)| (hz, duty as f64 / 65535.0)); }
            if signal != self.pwm[pin as usize] {
                self.pwm[pin as usize] = signal;
                self.board.pwm_changed(pin, signal);
                let now = self.cycles;
                self.speaker.pwm(now, pin, signal);
            }
        }
    }
    /// Hand finished RMT transmissions to the board as bits: a pulse pair is a one when its
    /// high part is the longer (the encoding of the addressable LEDs).
    fn deliver_rmt(&mut self) {
        for (channel, pulses) in std::mem::take(&mut self.periph.rmt.done) {
            let Some(pin) = self.periph.gpio.pin_for_signal(periph::SIG_RMT_OUT0 + channel as u32) else { continue };
            let mut bits = Vec::with_capacity(pulses.len() / 2);
            let mut high: Option<u16> = None;
            for (level, duration) in pulses {
                match (level, high) {
                    (true, _) => high = Some(duration),
                    (false, Some(h)) => { bits.push(h > duration); high = None; }
                    (false, None) => {}
                }
            }
            if !bits.is_empty() { self.board.rmt_frame(pin, &bits); }
        }
    }
    fn deliver_gpio_outputs(&mut self) {
        // what the pads are driven to as plain GPIOs: a pin handed to a peripheral signal is not
        let g = &self.periph.gpio.g;
        let mut plain = 0u64;
        for pin in 0..40 { if g.func_out_sel[pin] & 0x1ff == periph::SIG_GPIO { plain |= 1 << pin; } }
        let (out, enable) = g.driven();
        let drive = (enable & plain, out);
        if g.changes.is_empty() && drive == self.gpio_drive { return; }
        self.gpio_drive = drive;
        let changes = std::mem::take(&mut self.periph.gpio.g.changes);
        if let Some(events) = &mut self.gpio_events { for &(pin, level) in &changes { events.push((self.cycles, pin, level)); } }
        // the speaker hears a pin software drives, not one a peripheral signal has
        if self.speaker.pin.is_some_and(|p| plain & (1 << p) != 0) { self.speaker.gpio(self.cycles, &changes); }
        self.board.gpio_output_at(self.cycles, &changes, drive.0, drive.1);
        // what the board answers at once (a slave's data line following the clock) is visible to the next read
        if self.board_edges { self.deliver_board_inputs(); }
    }

    fn periph_read(&mut self, addr: u32) -> u32 {
        if (MMU_TABLE..MMU_TABLE + 2 * MMU_ENTRIES as u32 * 4).contains(&addr) {
            let i = ((addr - MMU_TABLE) >> 2) as usize;
            return self.mmu[i / MMU_ENTRIES][i % MMU_ENTRIES];
        }
        // the SPI controllers' registers do not depend on time (see `spi_storage`)
        if let Some(i) = self.spi_storage(addr & !3, false) { return self.periph.spi[i].read(addr & 0xfff & !3); }
        self.flush_ticks();                                 // registers show exact time
        if self.board_edges && matches!(addr & !3, 0x3FF4_403C | 0x3FF4_4040) { self.deliver_board_inputs(); self.refresh_tick_budget(); }
        self.periph.read32(addr)
    }

    /// A register of the general-purpose SPI controllers (SPI2, SPI3) that is plain storage:
    /// on a read, those the model keeps itself (not its fallback storage, which `mmio::read32`
    /// completes from the register description); on a write, the transaction setup (ADDR..PIN)
    /// and the data buffer.
    /// None while register accesses are being logged or observed.
    #[inline(always)]
    fn spi_storage(&self, a: u32, write: bool) -> Option<usize> {
        let (block, off) = (a.wrapping_sub(PERIPH_BASE) >> 12, a & 0xfff);
        let i = match block { 0x64 => 2, 0x65 => 3, _ => return None };
        if write && !matches!(off, 0x04..=0x34 | 0x80..=0xbc) { return None; }
        if !write && !matches!(off, 0x00..=0x08 | 0x10 | 0x18..=0x2c | 0x34 | 0x38 | 0x80..=0xbc | 0x104 | 0x108 | 0x114 | 0x3fc) { return None; }
        // not under `--log-periph`, which must not change timing (the bypass skips `flush_ticks`):
        // the census misses fallback writes to SPI2/SPI3 here
        if self.periph.misc.log_all || self.periph.misc.mmio_log.is_some() { return None; }
        Some(i)
    }

    fn periph_write(&mut self, addr: u32, v: u32) {
        if (MMU_TABLE..MMU_TABLE + 2 * MMU_ENTRIES as u32 * 4).contains(&addr) {
            let i = ((addr - MMU_TABLE) >> 2) as usize;
            let slot = &mut self.mmu[i / MMU_ENTRIES][i % MMU_ENTRIES];
            if *slot != v & 0x1ff { *slot = v & 0x1ff; if i < MMU_ENTRIES { self.invalidate_tlb(); } }
            return;
        }
        let a = addr & !3;
        // The SPI controllers' transaction setup and data buffer (ADDR..PIN, W0..W15) are plain
        // storage: a transaction runs when CMD is written, at that write. Filling them needs
        // neither device time nor a look at the interrupt lines, and display and flash drivers
        // write them millions of times.
        if let Some(i) = self.spi_storage(a, true) {
            let off = a & 0xfff;
            if off >= 0x80 { self.periph.spi[i].w[((off - 0x80) / 4) as usize] = v; } else { self.periph.spi[i].regs.write(off, v); }
            return;
        }
        self.deliver_ticks();
        let old_input = self.periph.gpio.g.input;
        let fx = self.periph.write32(a, v);
        // DPORT_CPU_PER_CONF, RTC_CNTL_CLK_CONF, APB_CTRL_SYSCLK_CONF: the CPU clock
        if matches!(a, 0x3ff0_003c | 0x3ff4_8070 | 0x3ff6_6000) { self.refresh_cpu_clock(); }
        if (a - PERIPH_BASE) >> 12 == 0x44 || !self.periph.gpio.g.changes.is_empty() { self.deliver_gpio_outputs(); }
        match ((a - PERIPH_BASE) >> 12, (a - PERIPH_BASE) & 0xfff) {
            (0x59 | 0x5e | 0x6c, _) | (0x44, 0x530..=0x5cc) => self.deliver_pwm(),
            // RTC_IO_PAD_DAC1 / PAD_DAC2: the DACs on GPIO 25 and 26 (XPD_DAC bit 18, the value in 19..26)
            (0x48, off @ (0x484 | 0x488)) if self.speaker.pin == Some(if off == 0x484 { 25 } else { 26 }) => {
                let v = self.periph.read32(a);
                let now = self.cycles;
                self.speaker.audio.dac(now, (v & (1 << 18) != 0).then_some((v >> 19) as u8));
            }
            _ => {}
        }
        // RTC_MEM_CONF (0x3FF4_8100): START (8) runs the CRC of LEN + 1 words of RTC FAST memory from
        // word ADDR into RTC_MEM_CRC_RES, FINISH (31) shows it is there. The ROM and ESP-IDF take
        // it over the wake stub before a deep sleep and compare it after. Which CRC it is is a
        // guess (CRC-32, little endian): only the hardware ever computes it.
        if a == 0x3ff4_8100 {
            let conf = self.periph.rtc.ram.read(0x100) & !(1 << 31);
            if v & 1 << 8 != 0 {
                let (from, words) = ((v >> 9 & 0x7ff) as usize * 4, (v >> 20 & 0x7ff) as usize + 1);
                let crc = self.rtc_fast.iter().chain(std::iter::repeat(&0)).skip(from).take(words * 4).fold(!0u32, |crc, &b| (0..8).fold(crc ^ b as u32, |c, _| c >> 1 ^ if c & 1 != 0 { 0xedb8_8320 } else { 0 }));
                self.periph.rtc.ram.write(0x104, !crc);
                self.periph.rtc.ram.write(0x100, conf | 1 << 31);
            } else { self.periph.rtc.ram.write(0x100, conf); }
        }
        // a transmission the MAC was just given starts contending now
        if (a - PERIPH_BASE) >> 12 == 0x73 && !self.periph.wifi.tx_pending.is_empty() { self.refresh_tick_budget(); }
        if fx.contains(WriteEffect::SPI_EXEC) {
            match (a - PERIPH_BASE) >> 12 { 0x43 => self.spi_memory(0), 0x42 => self.spi_memory(1), 0x64 => self.spi_transfer(2), 0x65 => self.spi_transfer(3), _ => {} }
        }
        // GPIO output writes are frequent and move an interrupt line only through an armed input
        if (0x3FF4_4004..=0x3FF4_4018).contains(&a) {
            self.irq_dirty |= self.periph.fabric.watched() || (old_input ^ self.periph.gpio.g.input) & self.periph.gpio.g.int_ena_pins != 0;
        } else {
            self.irq_dirty = true;
        }
        self.refresh_tick_budget();
    }

    fn spi_memory(&mut self, i: usize) {
        self.periph.spi[i].execute_memory(&mut self.flash, &mut self.psram);
        for (m, off, len) in std::mem::take(&mut self.periph.spi[i].dirty) {
            self.note_written(match m { DirtyMem::Flash => SRC_FLASH, DirtyMem::Psram => SRC_PSRAM }, off, len);
        }
    }

    /// Chip selects asserted for a transaction of general-purpose host `i`: the controller's
    /// own CS lines wherever the matrix (or the pad's native function) puts them, and every
    /// pin software holds low as a plain output.
    fn spi_pins(&self, i: usize, cs: [bool; 3]) -> SpiPins {
        let (signals, native): ([u32; 3], u8) = if i == 2 { ([periph::SIG_HSPICS0, periph::SIG_HSPICS1, 62], 15) } else { ([periph::SIG_VSPICS0, 69, 70], 5) };
        let mut mask = 0u64;
        for n in 0..3 {
            if !cs[n] { continue; }
            if let Some(pin) = self.periph.gpio.pin_for_signal(signals[n]) { mask |= 1 << pin; }
        }
        // CS0 on its dedicated pad: IO_MUX function 1
        let native_off = if i == 2 { 0x3c } else { 0x6c };
        if cs[0] && (self.periph.io_mux.read(native_off) >> 12) & 7 == 1 { mask |= 1 << native; }
        for pin in 0..40u8 { if self.periph.gpio.driven_low(pin) { mask |= 1 << pin; } }
        SpiPins { sclk: 0, mosi: 0, miso: None, cs: mask }
    }

    fn spi_transfer(&mut self, i: usize) {
        let Some(t) = self.periph.spi[i].take_transfer() else { return };
        let tx = match t.tx_dma { Some(desc) => self.dma_gather(desc, t.tx_bits.div_ceil(8)), None => t.tx.clone() };
        if self.periph.spi[i].log { if let Some(desc) = t.tx_dma { eprintln!("[spi{i}] dma out from {desc:#010x}: {} bytes, {} non-zero, {:02x?}", tx.len(), tx.iter().filter(|&&b| b != 0).count(), &tx[..tx.len().min(8)]); } }
        let pins = self.spi_pins(i, t.cs);
        let mut rx = self.board.spi_exchange(&SpiTransfer { host: i as u8, pins, pre: &t.pre, pre_bits: t.pre_bits, dummy_bits: t.dummy_bits, tx: &tx, tx_bits: t.tx_bits.min(tx.len() * 8),
                                                         rx_bits: t.rx_bits, full_duplex: t.full_duplex, cs_keep: t.cs_keep });
        // the host's own MOSI (HSPID 10, VSPID 65) on the pad its MISO (HSPIQ 9, VSPIQ 64) comes from:
        // in full duplex it hears what it sends
        let (q, d) = if i == 2 { (9, 10) } else { (64, 65) };
        let g = &self.periph.gpio.g;
        if t.full_duplex && t.rx_bits > 0 && g.input_route(q).is_some_and(|(pin, invert)| !invert && pin < 40 && g.func_out_sel[pin as usize] & 0x3ff == d) { rx = tx.clone(); }
        if let Some(desc) = t.rx_dma { self.dma_scatter(desc, &rx); }
        self.periph.spi[i].finish_transfer(&t, &rx);
    }

    // ---------------------------------------------------------------- I2S DMA
    fn i2s_step(&mut self, cycles: u64) {
        for i in 0..2 {
            let due = self.periph.i2s[i].tx_due(cycles, CPU_HZ);
            if due > 0 { self.i2s_transmit(i, due); }
            // only I2S0 has the camera signals (I2S0I_V_SYNC / H_SYNC / H_ENABLE / DATA_IN)
            if i == 0 && self.periph.i2s[0].camera_mode() { self.i2s_camera_step(cycles); continue; }
            let due = self.periph.i2s[i].rx_due(cycles, CPU_HZ);
            if due > 0 { self.i2s_receive(i, due); }
        }
    }

    /// The camera on I2S0's parallel input. The bus is modelled a frame at a time: at the start
    /// of every frame period the board's sensor gives its frame and VSYNC rises on the pin the
    /// GPIO matrix routes to I2S0I_V_SYNC (esp32-camera takes a GPIO interrupt on that pin's
    /// rising edge and starts the receiver then); after a blanking time the bytes follow at a
    /// steady pace while the receiver runs, and are lost while it does not. Ten frames a
    /// second, VSYNC high for the first 1 % of the period, data from 5 % to 55 % are guesses,
    /// the same pacing as the S3's LCD_CAM model.
    fn i2s_camera_step(&mut self, cycles: u64) {
        const PERIOD: u64 = CPU_HZ / 10;
        const VSYNC_END: u64 = PERIOD / 100;
        const DATA_START: u64 = PERIOD / 20;
        const DATA_LEN: u64 = PERIOD / 2;
        self.camera_vsync_pin();
        let mut acc = self.periph.i2s[0].camera.acc + cycles;
        if acc >= PERIOD {
            acc %= PERIOD;
            let frame = self.board.camera_frame().map(|(_, _, f)| f);
            let running = self.periph.i2s[0].rx_running();
            let cam = &mut self.periph.i2s[0].camera;
            if cam.frame.as_ref().is_some_and(|f| cam.pos < f.len()) { cam.lost += 1; }
            if frame.is_some() { cam.frames += 1; }
            if self.debug.has("camera") { eprintln!("[camera] VSYNC {}: {} bytes; I2S0 receiver {}", cam.frames, frame.as_ref().map_or(0, |f| f.len()), if running { "running" } else { "stopped" }); }
            let cam = &mut self.periph.i2s[0].camera;
            cam.frame = frame; cam.pos = 0;
            self.camera_vsync(true);
        }
        self.periph.i2s[0].camera.acc = acc;
        if acc >= VSYNC_END && self.periph.i2s[0].camera.vsync { self.camera_vsync(false); }
        let cam = &mut self.periph.i2s[0].camera;
        let Some(frame) = cam.frame.clone() else { return };
        let due = ((acc.saturating_sub(DATA_START) as u128 * frame.len() as u128) / DATA_LEN as u128).min(frame.len() as u128) as usize;
        if due <= cam.pos { return; }
        let chunk = &frame[cam.pos..due];
        cam.pos = due;
        if !self.periph.i2s[0].rx_running() { return; }
        let words = self.periph.i2s[0].camera_words(chunk);
        self.periph.i2s[0].camera.delivered += chunk.len() as u64;
        self.i2s_camera_receive(&words);
    }
    /// VSYNC as the sensor drives it, on the pin routed to I2S0I_V_SYNC (signal 191,
    /// soc/gpio_sig_map.h) through the matrix (FUNCn_IN_SEL bit 7).
    fn camera_vsync(&mut self, level: bool) {
        self.periph.i2s[0].camera.vsync = level;
        if let Some(pin) = self.periph.i2s[0].camera.pin { if self.periph.gpio.g.set_input(pin, level) { self.irq_dirty = true; } }
    }
    /// The sensor drives VSYNC from the moment the pin is routed: low between frames.
    fn camera_vsync_pin(&mut self) {
        let sel = self.periph.gpio.g.func_in_sel[periph::SIG_I2S0I_V_SYNC as usize];
        let pin = (sel & 0x80 != 0 && sel & 0x3f < 40).then_some((sel & 0x3f) as u8);
        if pin != self.periph.i2s[0].camera.pin {
            self.periph.i2s[0].camera.pin = pin;
            let level = self.periph.i2s[0].camera.vsync;
            self.camera_vsync(level);
        }
    }
    /// FIFO words into the receive descriptors. IN_SUC_EOF comes every RXEOF_NUM words and ends
    /// the descriptor it falls in (its length and EOF bit written back); a full descriptor
    /// raises IN_DONE.
    fn i2s_camera_receive(&mut self, data: &[u8]) {
        let eof_bytes = self.periph.i2s[0].rx_eof_num().saturating_mul(4);
        let mut done = 0usize;
        for _ in 0..4096 {
            if done >= data.len() { break; }
            let desc = self.periph.i2s[0].rx_desc;
            if desc == 0 { break; }
            let (dw0, buf) = (self.word(desc), self.word(desc.wrapping_add(4)));
            let next = self.word(desc.wrapping_add(8));
            let (size, pos) = (dw0 & 0xfff, self.periph.i2s[0].rx_pos);
            let until_eof = eof_bytes.saturating_sub(self.periph.i2s[0].camera.since_eof).max(1);
            let n = (size.saturating_sub(pos) as usize).min(data.len() - done).min(until_eof as usize);
            if size == 0 { break; }
            self.guest_write(buf.wrapping_add(pos), &data[done..done + n]);
            done += n;
            let dev = &mut self.periph.i2s[0];
            dev.rx_pos += n as u32;
            dev.camera.since_eof += n as u32;
            let eof = dev.camera.since_eof >= eof_bytes;
            if dev.rx_pos >= size || eof {
                let length = dev.rx_pos;
                dev.int_raw |= i2s::INT_IN_DONE;
                if eof { dev.int_raw |= i2s::INT_IN_SUC_EOF; dev.ram.write(0x3c, desc); dev.camera.since_eof = 0; }
                dev.rx_pos = 0;
                dev.rx_desc = next;
                if next == 0 { dev.int_raw |= i2s::INT_IN_DSCR_EMPTY; }
                self.irq_dirty = true;
                let _ = self.write32(desc, size | (length << 12) | if eof { 1 << 30 } else { 0 });
            }
        }
    }
    fn i2s_transmit(&mut self, i: usize, mut bytes: u32) {
        for _ in 0..64 {
            let desc = self.periph.i2s[i].tx_desc;
            if bytes == 0 || desc == 0 { break; }
            let (dw0, buf, next) = (self.word(desc), self.word(desc.wrapping_add(4)), self.word(desc.wrapping_add(8)));
            let (len, pos) = ((dw0 >> 12) & 0xfff, self.periph.i2s[i].tx_pos);
            let n = bytes.min(len.saturating_sub(pos));
            if n > 0 { let data = self.guest_read(buf.wrapping_add(pos), n as usize); self.i2s_play(i, &data); }
            bytes -= n;
            let dev = &mut self.periph.i2s[i];
            dev.tx_pos += n;
            if dev.tx_pos >= len {
                // this descriptor is done: OUT_DONE, and OUT_EOF with its address if it is marked
                dev.int_raw |= i2s::INT_OUT_DONE;
                if dw0 & (1 << 30) != 0 { dev.int_raw |= i2s::INT_OUT_EOF; dev.ram.write(0x38, desc); }
                dev.tx_pos = 0;
                dev.tx_desc = next;
                if next == 0 { dev.int_raw |= i2s::INT_OUT_TOTAL_EOF; }
                // LC_CONF.OUT_AUTO_WRBACK: the controller writes the descriptor back with its owner
                // bit cleared, which is how a driver that refills a running chain (esp-hal's
                // stream buffer) learns that the buffer is its own again
                let wrback = dev.ram.read(0x60) & (1 << 6) != 0;
                self.irq_dirty = true;
                if wrback { let _ = self.write32(desc, dw0 & !(1 << 31)); }
            }
        }
        let dev = &mut self.periph.i2s[i];
        if dev.pcm.len() > self.audio_keep { let excess = dev.pcm.len() - self.audio_keep; dev.pcm.drain(..excess); }
    }
    /// Bytes the transmitter `i` sends: the part on the pin the GPIO matrix routes its serial
    /// data output to (`i2s::SIG_DATA_OUT`) plays them, and what it makes of them is what the
    /// host hears. When the matrix sends the signal to several pins, the lowest one plays. A
    /// buzzer straight on the line (the board's speaker pin) hears the line's mean level.
    fn i2s_play(&mut self, i: usize, data: &[u8]) {
        let line = self.periph.gpio.pin_for_signal(i2s::SIG_DATA_OUT[i]);
        if line.is_some() && line == self.speaker.pin {
            let dev = &mut self.periph.i2s[i];
            let levels = dev.line_levels(data);
            dev.frames_out += levels.len() as u64;
            let rate = dev.tx_frame_rate();
            let now = self.cycles;
            self.speaker.line(now, rate, &levels);
            return;
        }
        if let Some(pin) = line { self.i2s_loop(i, pin, data); }
        let mut samples = self.periph.i2s[i].samples_of(data);
        if self.periph.i2s[i].serial_out() {
            if let Some(pin) = self.periph.gpio.pin_for_signal(i2s::SIG_DATA_OUT[i]) {
                self.i2s_pins(i, true);
                let dev = &mut self.periph.i2s[i];
                let (rate, channels) = (dev.tx_frame_rate(), dev.channels() as u8);
                self.board.i2s_output(pin, rate, channels, &mut samples);
            }
        }
        self.periph.i2s[i].sent(&samples);
    }
    /// The frames unit `from` sends on `pin` (left, right as `samples_of` has them), for a running
    /// receiver whose data input the matrix takes from the same pad. The two are taken to share a
    /// clock: a frame out is a frame in.
    fn i2s_loop(&mut self, from: usize, pin: u8, data: &[u8]) {
        for to in 0..2 {
            let sel = self.periph.gpio.g.func_in_sel[if to == 0 { 155 } else { 181 }];
            if sel & 0x80 == 0 || (sel & 0x3f) as u8 != pin { continue; }
            if !self.periph.i2s[to].rx_running() { self.i2s_line[to].clear(); continue; }
            let channels = self.periph.i2s[from].channels() as usize;
            let samples = self.periph.i2s[from].samples_of(data);
            let queue = &mut self.i2s_line[to];
            for f in samples.chunks_exact(channels) { queue.push_back([f[0], *f.last().unwrap()]); }
            let excess = queue.len().saturating_sub(4096);
            queue.drain(..excess);
        }
    }
    /// Receive data from a transmitter of the chip on the same pad (`i2s_loop`), if one drives it.
    fn i2s_looped(&mut self, i: usize, bytes: u32) -> Option<Vec<u8>> {
        let sel = self.periph.gpio.g.func_in_sel[if i == 0 { 155 } else { 181 }];
        let pin = (sel & 0x80 != 0).then_some((sel & 0x3f) as usize).filter(|&p| p < 40)?;
        if !i2s::SIG_DATA_OUT.contains(&(self.periph.gpio.g.func_out_sel[pin] & 0x1ff)) { return None; }
        let dev = &mut self.periph.i2s[i];
        let frames = if dev.rx_layout().1 == 1 { dev.samples_needed(bytes) } else { (bytes / dev.rx_frame_bytes()) as usize };
        let queue = &mut self.i2s_line[i];
        let line: Vec<[i16; 2]> = (0..frames).map(|_| queue.pop_front().unwrap_or([0; 2])).collect();
        Some(dev.receive_line(bytes, &line))
    }
    /// What the board puts on the receiver's data input for `bytes` of receive data: one sample
    /// a frame, at the receive rate. The data input is I2SnI_DATA_IN15 (soc/esp32/include/soc/
    /// gpio_sig_map.h: 155 and 181), the signal ESP-IDF routes for standard and PDM receive
    /// (`data_in_sig` in components/soc/esp32/i2s_periph.c).
    fn i2s_sound(&mut self, i: usize, bytes: u32) -> Vec<i16> {
        let dev = &self.periph.i2s[i];
        let frames = dev.samples_needed(bytes);
        let sel = self.periph.gpio.g.func_in_sel[if i == 0 { 155 } else { 181 }];
        let pin = (sel & 0x80 != 0).then_some((sel & 0x3f) as u8).filter(|&p| p < 40);
        let rate = dev.rx_rate();
        if pin.is_some() { self.i2s_pins(i, false); }
        pin.and_then(|pin| self.board.i2s_input(pin, rate, 1, frames)).unwrap_or_default()
    }
    /// Tell the board which side of unit `i` moves data and which I2S clocks the GPIO matrix
    /// puts on the pins (`esp_soc::board::I2sPins`).
    fn i2s_pins(&mut self, i: usize, tx: bool) {
        let (sel, i2s) = (&self.periph.gpio.g.func_out_sel, &self.periph.i2s);
        let pins = esp_soc::board::I2sPins::of(i as u8, tx, 40, |p| sel[p as usize] & 0x1ff, &i2s::SIG_CLOCKS, |u, t| i2s[u as usize].side(t));
        self.board.i2s_pins(&pins);
    }
    /// A TDM source on the receiver's data input: the slots of `bytes` of receive data as the
    /// source sends them (`tdm_slots` a frame), when the source sends a TDM frame the receiver's
    /// layout takes as whole 32-bit words (see `I2s::receive_tdm`). None otherwise.
    fn i2s_tdm_sound(&mut self, i: usize, bytes: u32) -> Option<(Vec<i16>, usize)> {
        let sel = self.periph.gpio.g.func_in_sel[if i == 0 { 155 } else { 181 }];
        let pin = (sel & 0x80 != 0).then_some((sel & 0x3f) as u8).filter(|&p| p < 40)?;
        let dev = &self.periph.i2s[i];
        let (word, channels) = dev.rx_layout();
        let slot_bits = self.board.i2s_input_tdm_bits(pin)?;
        if word != 4 || !matches!(slot_bits, 16 | 32) { return None; }
        let per_word = (32 / slot_bits) as usize;
        let slots = channels as usize * per_word;
        let frames = (bytes / (word * channels)) as usize;
        let rate = dev.rx_rate();
        self.i2s_pins(i, false);
        let wire = self.board.i2s_input(pin, rate, slots as u8, frames)?;
        Some((wire, per_word))
    }
    fn i2s_receive(&mut self, i: usize, mut bytes: u32) {
        for _ in 0..64 {
            let desc = self.periph.i2s[i].rx_desc;
            if bytes == 0 || desc == 0 { break; }
            let (dw0, buf, next) = (self.word(desc), self.word(desc.wrapping_add(4)), self.word(desc.wrapping_add(8)));
            let (size, pos) = (dw0 & 0xfff, self.periph.i2s[i].rx_pos);
            let n = bytes.min(size.saturating_sub(pos));
            if n > 0 {
                let data = if let Some(data) = self.i2s_looped(i, n) { data } else {
                    match self.i2s_tdm_sound(i, n) {
                        Some((wire, per_word)) => self.periph.i2s[i].receive_tdm(n, &wire, per_word),
                        None => { let sound = self.i2s_sound(i, n); self.periph.i2s[i].receive(n, &sound) }
                    }
                };
                self.guest_write(buf.wrapping_add(pos), &data);
            }
            bytes -= n;
            let full = pos + n >= size;
            if full { let _ = self.write32(desc, size | (size << 12) | (1 << 30)); }
            let dev = &mut self.periph.i2s[i];
            dev.rx_pos += n;
            if full {
                dev.int_raw |= i2s::INT_IN_DONE | i2s::INT_IN_SUC_EOF;
                dev.ram.write(0x3c, desc);
                dev.rx_pos = 0;
                dev.rx_desc = next;
                if next == 0 { dev.int_raw |= i2s::INT_IN_DSCR_EMPTY; }
                self.irq_dirty = true;
            }
        }
    }

    // ---------------------------------------------------------------- WiFi
    fn now_us(&self) -> u64 { self.cycles / (CPU_HZ / 1_000_000) }

    /// Transmit: fetch the queued frames from their descriptors, put them on the air, complete them.
    fn wifi_tx_step(&mut self) {
        for (slot, desc) in std::mem::take(&mut self.periph.wifi.tx_pending) {
            let (dw0, pkt) = (self.word(desc), self.word(desc.wrapping_add(4)));
            // the length counts the FCS, as the slot's PLCP LENGTH does (its field reads the same): the
            // MAC writes it, memory holds whatever was there
            let frame = self.guest_read(pkt, (((dw0 >> 12) & 0xfff) as usize).saturating_sub(4));
            if self.periph.wifi.log || self.debug.has("wifi-frames") { eprintln!("[wifi] TX slot {} desc {:#010x} pkt {:#010x} {}", slot, desc, pkt, world::wifi::describe(&frame)); }
            let now_us = self.now_us();
            // the rate the library chose: the slot's PLCP1 word (`mac_tx_set_plcp1`, 0x3FF7_4258 - 0x3C × slot)
            let phy = esp_soc::rx_ctrl::tx_phy(self.periph.phya.ram.read(0x258 - 0x3c * slot as u32), esp_soc::rx_ctrl::RateCodes::Ht);
            let out = self.periph.wifi.air.station_tx(&frame, TxVector { phy }, now_us);
            // the slot completes when the exchange is over: backoff, the frame, SIFS, the ACK
            self.periph.wifi.tx_completing.push((out.done_at_us, slot, out));
        }
    }
    /// Complete the transmissions whose exchange is over.
    fn wifi_tx_complete(&mut self) {
        let now_us = self.now_us();
        let mut i = 0;
        while i < self.periph.wifi.tx_completing.len() {
            if self.periph.wifi.tx_completing[i].0 <= now_us {
                let (_, slot, out) = self.periph.wifi.tx_completing.remove(i);
                // The outcome the library reads for the slot (`hal_mac_get_txq_pmd`: the word at
                // 0x3FF7_4270 - 0x3C × slot; bits 15:12 are the status `lmacProcessTxComplete`
                // dispatches on: 0 success, 1 RTS error, 2 CTS timeout, 4 TX error, 5 ACK timeout;
                // bit 24 marks bits 23:16, the ACK's SNR, as valid, else the library takes 127). Read
                // off the WiFi library's `lmac.o` (esp-wifi-sys 0.3.0) and libpp of ESP-IDF v5.5:
                // `hal_mac_get_txq_pmd`, `lmacProcessTxSuccess` -> `rcUpdateTxDone` -> `rcUpdateAckSnr`.
                let pmd = 0x270 - 0x3c * slot as u32;
                self.periph.phya.ram.write(pmd, out.result_word());
                self.periph.wifi.tx_done(slot);
                self.irq_dirty = true;
            } else { i += 1; }
        }
    }
    /// The air: what the access point and the network behind it send lands in the receive ring.
    fn wifi_air_step(&mut self) {
        let now_us = self.now_us();
        if self.periph.wifi.air.next_event_us().is_none_or(|t| now_us < t) { return; }
        // The ESP32's MAC takes frames while its list has descriptors left: it writes as many MPDUs
        // of a PPDU as fit and acknowledges those (a partial block-ack, a **guess**); with none
        // left it does not acknowledge, and the access point tries again. It does not wait for
        // software to recycle the last descriptor it filled: a driver that keeps frames in their
        // descriptors (m5grokbot's own receive ring) and the WiFi library's copy-and-recycle both
        // see what the hardware does. The air looks at the ring only when a PPDU is due.
        let (free_descriptors, free_bytes) = self.wifi_rx_capacity();
        let rx = RxView { free_descriptors, free_bytes, paced: false };
        let Some(ppdu) = self.periph.wifi.air.rx_due(now_us, &rx) else { return };
        let mut accepted = 0u64;
        for (i, frame) in ppdu.mpdus.iter().enumerate() {
            let meta = RxMeta { ampdu: ppdu.meta.ampdu.map(|(n, _)| (n, i as u8)), ..ppdu.meta };
            // the hardware fills descriptors in order: after the first that cannot take a subframe,
            // none can
            if !self.wifi_rx_deliver(frame, &meta) { break; }
            accepted |= 1 << i;
        }
        self.periph.wifi.air.rx_result(ppdu.id, accepted, now_us);
    }
    /// The descriptors the MAC may fill, from where it writes next: hardware-owned (bit 31), empty
    /// (`has_data`, bit 30, clear), following `next` until it is 0; at most 64. And their bytes.
    fn wifi_rx_capacity(&mut self) -> (u32, u32) {
        let (mut n, mut bytes, mut d) = (0u32, 0u32, self.periph.wifi.rx_next);
        while d != 0 && n < 64 {
            let a = d | DMA_ADDR_BASE;
            let dw0 = self.word(a);
            if dw0 & (1 << 31) == 0 || dw0 & (1 << 30) != 0 { break; }
            n += 1; bytes += dw0 & 0xfff;
            d = self.word(a + 8) & 0xf_ffff;
        }
        (n, bytes)
    }
    /// One received frame into the next descriptor: the 28-byte `wifi_pkt_rx_ctrl` of this chip,
    /// the frame, its FCS; then the receive events. False when no descriptor could take it.
    fn wifi_rx_deliver(&mut self, frame: &[u8], meta: &RxMeta) -> bool {
        let desc = self.periph.wifi.rx_next;
        if desc == 0 { return false; }
        let desc = desc | DMA_ADDR_BASE;
        let (dw0, buf, next) = (self.word(desc), self.word(desc.wrapping_add(4)), self.word(desc.wrapping_add(8)));
        let total = 28 + frame.len() + 4;
        if dw0 & (1 << 31) == 0 || dw0 & (1 << 30) != 0 || buf == 0 || ((dw0 & 0xfff) as usize) < total { return false; }
        let (chan, log) = (meta.channel as u32, self.periph.wifi.air.logs_frames());
        let sig_len = (frame.len() + 4) as u32 & 0xfff;
        // word 0: rssi, rate, legacy length, and the address-filter results (slots 0 and 1 of 0x040.. / 0x000..)
        let dest: [u8; 6] = frame.get(4..10).and_then(|s| s.try_into().ok()).unwrap_or([0xff; 6]);
        let bssid: [u8; 6] = frame.get(16..22).and_then(|s| s.try_into().ok()).unwrap_or([0xff; 6]);
        let accepts = |addr: [u8; 6], own: [u8; 6]| addr == own || addr[0] & 1 != 0;
        // RSSI: the driver reports the raw value minus 96 (56 reads as -40 dBm in
        // `esp_wifi_sta_get_ap_info`); the rate, HT fields and aggregation as `wifi_pkt_rx_ctrl_t`
        let (phy0, w1) = esp_soc::rx_ctrl::phy_words(meta.phy, meta.ampdu);
        let mut w0 = (meta.rssi_dbm as i32 + 96).clamp(0, 255) as u32 | phy0 | (sig_len << 16);
        if accepts(dest, self.periph.wifi.mac_addr(0)) { w0 |= 1 << 28; }
        if accepts(dest, self.periph.wifi.mac_addr(1)) { w0 |= 1 << 29; }
        if accepts(bssid, self.periph.wifi.mac_addr(0)) { w0 |= 1 << 30; }
        if accepts(bssid, self.periph.wifi.mac_addr(1)) { w0 |= 1 << 31; }
        let ampdu_cnt = meta.ampdu.map_or(0, |(n, _)| n as u32);
        let w2 = (meta.noise_dbm as u8 as u32) | (ampdu_cnt << 8) | (chan << 16) | ((meta.secondary as u32) << 20);   // noise floor (signed dBm)
        let w6 = sig_len | (sig_len << 12);                                               // rx_state 0: no error
        let mut b = Vec::with_capacity(total);
        for w in [w0, w1, w2, meta.timestamp_us as u32, 0, 0, w6] { b.extend_from_slice(&w.to_le_bytes()); }
        b.extend_from_slice(frame);
        b.extend_from_slice(&world::wifi::fcs(frame).to_le_bytes());
        self.guest_write(buf, &b);
        // length recorded; has_data and owner both set, as the hardware leaves them
        let _ = self.write32(desc, (dw0 & !(0xfff << 12)) | ((total as u32) << 12) | (1 << 30) | (1 << 31));
        let w = &mut self.periph.wifi;
        w.rx_last = (desc & 0xf_ffff) | (1 << 24);
        w.rx_next = next & 0xf_ffff;
        w.events |= 0x0100_0024;
        if log { eprintln!("[wifi] RX -> desc {:#010x} {}", desc, world::wifi::describe(frame)); }
        self.irq_dirty = true;
        true
    }

    // ---------------------------------------------------------------- device time
    fn cadence_active(&self) -> bool {
        let p = &self.periph;
        // I2S streams and the air are paced by their own deadlines (`event_deadline`)
        p.i2s.iter().any(|i| i.camera_mode())
            || !p.wifi.tx_pending.is_empty() || !p.wifi.tx_completing.is_empty()
            || !p.gpio.g.changes.is_empty() || !p.gpio.g.input_changes.is_empty() || p.rmt.active()
    }
    /// How long device work may now be deferred: until the next timer alarm, the board's next
    /// event, or the backstop.
    pub fn refresh_tick_budget(&mut self) {
        let cap = if self.periph.rtc.sleep.asleep { ASLEEP_TICK_DEFER } else if self.cadence_active() { MAX_TICK_DEFER } else { QUIET_TICK_DEFER };
        let mut budget = self.periph.cycles_until_timer().clamp(1, cap);
        if self.periph.rtc.sleep.asleep {
            // everything but the RTC domain and the board stands still, what was due included
            if let Some(deadline) = self.board.next_deadline() {
                let until = u64::from(self.tick_pending).saturating_add(deadline.saturating_sub(self.cycles)).clamp(1, u64::from(cap));
                budget = budget.min(until as u32);
            }
            self.tick_budget = budget;
            return;
        }
        // the air names its next event (a PPDU's end, a beacon, the network's poll): no need to
        // look before it; once it is due, look every MAX_TICK_DEFER cycles as long as it stays due
        if let Some(t) = self.periph.wifi.air.next_event_us() {
            let until = u64::from(self.tick_pending).saturating_add((t * (CPU_HZ / 1_000_000)).saturating_sub(self.cycles));
            budget = budget.min(until.clamp(u64::from(MAX_TICK_DEFER), u64::from(cap)) as u32);
        }
        if let Some(deadline) = self.board.next_deadline() {
            let until = u64::from(self.tick_pending).saturating_add(deadline.saturating_sub(self.cycles)).clamp(1, u64::from(cap));
            budget = budget.min(until as u32);
        }
        if let Some(until) = self.event_deadline() { budget = budget.min(until.clamp(1, u64::from(cap)) as u32); }
        self.tick_budget = budget;
    }
    pub fn next_deadline(&self) -> u64 { self.tick_budget.saturating_sub(self.tick_pending).max(1) as u64 }
    /// Cycles from the last delivery of device time until the next thing an I2S stream or the air
    /// does by itself: a DMA
    /// descriptor that fills or empties (its interrupt), a frame the access point sends, a poll
    /// of the host's sockets. Device time is delivered exactly then rather than on a fixed
    /// cadence; in between, these models change nothing a register shows.
    fn event_deadline(&mut self) -> Option<u64> {
        let mut until: Option<u64> = None;
        let mut at = |c: u64| until = Some(until.map_or(c, |u| u.min(c)));
        for i in 0..2 {
            let (tx, txp, rx, rxp) = (self.periph.i2s[i].tx_desc, self.periph.i2s[i].tx_pos, self.periph.i2s[i].rx_desc, self.periph.i2s[i].rx_pos);
            if tx != 0 {
                let len = (self.dma_word(tx) >> 12) & 0xfff;
                if let Some(c) = self.periph.i2s[i].tx_cycles_until(len.saturating_sub(txp), CPU_HZ) { at(c); }
            }
            if rx != 0 {
                let size = self.dma_word(rx) & 0xfff;
                if let Some(c) = self.periph.i2s[i].rx_cycles_until(size.saturating_sub(rxp), CPU_HZ) { at(c); }
            }
        }
        let per_us = CPU_HZ / 1_000_000;
        let delivered = self.cycles - u64::from(self.tick_pending);
        let us_to_cycles = |us: u64| (us * per_us).saturating_sub(delivered).max(1);
        if let Some(e) = self.periph.wifi.air.next_event_us() { at(us_to_cycles(e)); }
        until
    }
    /// A word of guest memory as DMA reads it: no cache pricing, 0 where nothing is mapped.
    fn dma_word(&mut self, addr: u32) -> u32 {
        let mut b = [0u8; 4];
        if self.read_bulk(addr, &mut b) { u32::from_le_bytes(b) } else { 0 }
    }
    /// Deliver the deferred cycles to the device models now.
    /// Follow the CPU clock the registers select (`Peripherals::cpu_hz`).
    pub fn refresh_cpu_clock(&mut self) {
        let hz = self.periph.cpu_hz();
        let changed = self.cpu_clock.set_hz(hz);
        self.periph.uart_clocks();
        if changed && self.debug.has("clock") {
            eprintln!("[clock] {:.6} s: CPU at {} MHz", self.cycles as f64 / CPU_HZ as f64, hz as f64 / 1e6);
        }
    }
    pub fn flush_ticks(&mut self) {
        emu_core::prof!(DEVICE_TIME);
        if !self.deliver_ticks() { return; }
        emu_core::prof!(TICK_BUDGET);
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
    fn tick_impl(&mut self, cycles: u32) {
        { emu_core::prof!(DEVICE_SET); self.irq_dirty |= self.periph.tick(cycles as u64); }
        if self.periph.rtc.sleep.asleep {
            // the digital part stands still; what happens on the pads can wake it
            if self.board_edges { self.deliver_board_inputs(); } else { self.board.advance_to(self.cycles); }
            if !self.periph.gpio.g.changes.is_empty() { self.deliver_gpio_outputs(); }
            return;
        }
        emu_core::prof!(DEVICE_BOARD);
        if !self.periph.rmt.done.is_empty() { self.deliver_rmt(); }
        // a duty written earlier takes effect at the timer's overflow
        let latched = self.periph.ledc.latched();
        if latched != self.ledc_latched { self.ledc_latched = latched; self.deliver_pwm(); }
        if self.board_edges { self.deliver_board_inputs(); } else { self.board.advance_to(self.cycles); }
        { emu_core::prof!(DEVICE_AUDIO); self.i2s_step(cycles as u64); }
        if !self.periph.wifi.tx_pending.is_empty() { self.wifi_tx_step(); }
        if !self.periph.wifi.tx_completing.is_empty() { self.wifi_tx_complete(); }
        let now_us = self.now_us();
        if self.periph.wifi.air.next_event_us().is_some_and(|t| now_us >= t) {
            if self.periph.wifi.air.has_ap() { self.wifi_air_step(); }
            if self.periph.wifi.air.net().is_some() { self.periph.wifi.air.advance_to(now_us); }
        }
        if !self.periph.gpio.g.changes.is_empty() { self.deliver_gpio_outputs(); }
        if self.periph.btcore.wants_service() {
            // the Bluetooth core reads its event table and control structures from exchange memory
            let em = (crate::btdm::EM_BASE - DRAM_LOW) as usize;
            self.periph.btcore.service(&mut self.dram[em..em + 0x8000], &mut self.periph.wifi.air);
            esp_periph::Dispatch::refresh_optional(&mut self.periph, 0x71);
            self.irq_dirty = true;
        }
        if self.periph.btcore.enabled() {
            let cycles = self.cycles;
            self.air_host.pump(&mut self.periph.wifi.air, cycles / (CPU_HZ / 1_000_000));
            for line in self.air_host.drain_log() { eprintln!("[ble] t={:.6}s {line}", cycles as f64 / CPU_HZ as f64); }
            for line in self.periph.wifi.air.bt.log.drain(..) { eprintln!("[bt] t={:.6}s {line}", cycles as f64 / CPU_HZ as f64); }
        }
    }

    // ---------------------------------------------------------------- accessors
    fn fault<T>(&mut self, addr: u32, write: bool, f: Fault) -> Result<T, Fault> { self.last_fault = Some((addr, write)); Err(f) }
}

impl Bus for SocBus {
    fn read8(&mut self, addr: u32) -> Result<u8, Fault> {
        if let Some(p) = Self::periph_addr(addr) { return Ok(esp_periph::mmio::subword_load(self.periph_read(p & !3), p, 1) as u8); }
        match self.lookup_priced(addr, false) {
            Some(e) => Ok(self.buf(e.src as u8)[e.off as usize + (addr - e.lo) as usize]),
            None => self.fault(addr, false, Fault::Unmapped),
        }
    }
    fn read16(&mut self, addr: u32) -> Result<u16, Fault> {
        if let Some(p) = Self::periph_addr(addr) { return Ok(esp_periph::mmio::subword_load(self.periph_read(p & !3), p, 2) as u16); }
        match self.lookup_priced(addr, false) {
            Some(e) if e.hi - addr >= 2 => { let o = e.off as usize + (addr - e.lo) as usize; Ok(u16::from_le_bytes(self.buf(e.src as u8)[o..o + 2].try_into().unwrap())) }
            Some(_) => Ok(u16::from_le_bytes([self.read8(addr)?, self.read8(addr.wrapping_add(1))?])),
            None => self.fault(addr, false, Fault::Unmapped),
        }
    }
    fn read32(&mut self, addr: u32) -> Result<u32, Fault> {
        if let Some(p) = Self::periph_addr(addr) {
            if p & 3 != 0 { return self.fault(addr, false, Fault::Misaligned); }
            return Ok(self.periph_read(p));
        }
        match self.lookup_priced(addr, false) {
            Some(e) if e.hi - addr >= 4 => { let o = e.off as usize + (addr - e.lo) as usize; Ok(u32::from_le_bytes(self.buf(e.src as u8)[o..o + 4].try_into().unwrap())) }
            Some(_) => Ok(u32::from_le_bytes([self.read8(addr)?, self.read8(addr.wrapping_add(1))?, self.read8(addr.wrapping_add(2))?, self.read8(addr.wrapping_add(3))?])),
            None => self.fault(addr, false, Fault::Unmapped),
        }
    }
    fn write8(&mut self, addr: u32, v: u8) -> Result<(), Fault> {
        if let Some(p) = Self::periph_addr(addr) {
            // a byte store into a register: a read-modify-write of the word (`mmio::subword_load`)
            let old = self.periph_read(p & !3);
            self.periph_write(p & !3, esp_periph::mmio::subword_store(old, p, v as u32, 1));
            return Ok(());
        }
        match self.lookup_priced(addr, true) {
            Some(e) if e.writable != 0 => { let rel = (addr - e.lo) as usize; self.buf_mut(e.src as u8)[e.off as usize + rel] = v; if e.code != 0 { self.bump(e.vbase, rel, 1); } Ok(()) }
            _ => self.fault(addr, true, Fault::Prohibited),
        }
    }
    fn write16(&mut self, addr: u32, v: u16) -> Result<(), Fault> {
        if let Some(p) = Self::periph_addr(addr) {
            let old = self.periph_read(p & !3);
            self.periph_write(p & !3, esp_periph::mmio::subword_store(old, p, v as u32, 2));
            return Ok(());
        }
        match self.lookup_priced(addr, true) {
            Some(e) if e.writable != 0 && e.hi - addr >= 2 => {
                let rel = (addr - e.lo) as usize; let o = e.off as usize + rel;
                self.buf_mut(e.src as u8)[o..o + 2].copy_from_slice(&v.to_le_bytes());
                if e.code != 0 { self.bump(e.vbase, rel, 2); }
                Ok(())
            }
            Some(e) if e.writable != 0 => { let b = v.to_le_bytes(); self.write8(addr, b[0])?; self.write8(addr.wrapping_add(1), b[1]) }
            _ => self.fault(addr, true, Fault::Prohibited),
        }
    }
    fn write32(&mut self, addr: u32, v: u32) -> Result<(), Fault> {
        if let Some(p) = Self::periph_addr(addr) {
            if p & 3 != 0 { return self.fault(addr, true, Fault::Misaligned); }
            self.periph_write(p, v);
            return Ok(());
        }
        match self.lookup_priced(addr, true) {
            Some(e) if e.writable != 0 && e.hi - addr >= 4 => {
                let rel = (addr - e.lo) as usize; let o = e.off as usize + rel;
                self.buf_mut(e.src as u8)[o..o + 4].copy_from_slice(&v.to_le_bytes());
                if e.code != 0 { self.bump(e.vbase, rel, 4); }
                Ok(())
            }
            Some(e) if e.writable != 0 => { let b = v.to_le_bytes(); for i in 0..4 { self.write8(addr + i, b[i as usize])?; } Ok(()) }
            _ => self.fault(addr, true, Fault::Prohibited),
        }
    }
    fn fetch(&mut self, pc: u32) -> Result<[u8; 4], Fault> {
        let Some(e) = self.lookup(pc) else { return self.fault(pc, false, Fault::Unmapped) };
        let o = e.off as usize + (pc - e.lo) as usize;
        let b = self.buf(e.src as u8);
        if let Some(w) = b.get(o..o + 4) { return Ok(w.try_into().unwrap()); }
        let mut r = [0u8; 4];
        for (i, byte) in r.iter_mut().enumerate() { if let Some(x) = b.get(o + i) { *byte = *x; } }
        Ok(r)
    }
    #[inline(always)]
    fn page_versions(&self) -> &[u32] { &self.page_ver }
    fn code_page(&mut self, pc: u32) -> u32 {
        match self.lookup(pc) { Some(e) => e.vbase + ((pc - e.lo) >> VPAGE_SHIFT), None => self.page_ver.len() as u32 - 1 }
    }
    fn note_code_page(&mut self, vidx: u32) { self.watch_code_page(vidx); }
    #[inline(always)]
    fn note_pc(&mut self, pc: u32) { self.periph.misc.cur_pc = pc; }
    #[inline(always)]
    fn block_break(&self) -> bool { self.irq_dirty }
    fn take_timing_penalty(&mut self) -> u32 { std::mem::take(&mut self.timing_penalty) }
    /// With the cache model on, CPU accesses to flash and PSRAM are priced in `lookup_priced`.
    fn priced_sources(&self) -> Option<u32> { Some(if self.ext_cache.is_some() { 1 << SRC_FLASH | 1 << SRC_PSRAM } else { 0 }) }
    fn timing_penalty_view(&mut self) -> emu_core::bus::PenaltyView { emu_core::bus::PenaltyView::At(&self.timing_penalty) }
    fn mru_tags(&mut self) -> Option<emu_core::bus::MruTags> { self.ext_cache.as_mut().map(|c| c.mru_tags(SRC_PSRAM as u32)) }
    fn tlb_entry(&mut self, addr: u32) -> Option<TlbEntry> { if Self::periph_addr(addr).is_some() { None } else { self.lookup(addr) } }
    #[inline(always)]
    fn chain_allowed(&self) -> bool { !self.irq_dirty && !self.periph.rtc.sw_reset }
    fn fast_mem(&mut self) -> Option<FastMem> { Some(FastMem { tlb: self.tlb.as_ptr(), page_ver: self.page_ver.as_mut_ptr() }) }
    fn read_bulk(&mut self, addr: u32, out: &mut [u8]) -> bool {
        if Self::periph_addr(addr).is_some() { return false; }
        let Some(e) = self.lookup(addr) else { return false };
        if u64::from(addr) + out.len() as u64 > u64::from(e.hi) { return false; }
        let o = e.off as usize + (addr - e.lo) as usize;
        match self.buf(e.src as u8).get(o..o + out.len()) { Some(bytes) => { out.copy_from_slice(bytes); true } None => false }
    }
    /// Time passes: returns 1 when interrupt inputs may have changed.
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

#[cfg(test)]
mod tests {
    use super::*;

    fn bus() -> SocBus { SocBus::new(4 << 20, 4 << 20, [0x24, 0x0a, 0xc4, 0, 0, 1]) }

    #[test]
    fn time_follows_the_cpu_clock_the_registers_select() {
        let mut b = bus();
        b.tick(100);
        assert_eq!(b.cycles, 600, "out of reset the CPU runs from the 40 MHz crystal");
        b.write32(0x3ff4_8070, 1 << 27).unwrap();                         // SOC_CLK_SEL = PLL
        b.write32(0x3ff0_003c, 0).unwrap();                               // CPUPERIOD_SEL: 80 MHz
        b.tick(100);
        assert_eq!(b.cycles, 900);
        assert_eq!(esp_soc::SocBus::cpu_cycles_in(&b, 300), 100);
        b.write32(0x3ff0_003c, 1).unwrap();                               // 160 MHz: 3 per 2 cycles
        b.tick(2);
        assert_eq!(b.cycles, 903);
        b.write32(0x3ff0_003c, 2).unwrap();                               // 240 MHz: one per cycle
        b.tick(100);
        assert_eq!(b.cycles, 1003);
        b.write32(0x3ff4_8070, 0).unwrap();                               // back to the crystal,
        b.write32(0x3ff6_6000, 1).unwrap();                               // divided by two: 20 MHz
        b.tick(10);
        assert_eq!(b.cycles, 1123);
    }

    #[test]
    fn internal_memories_are_where_the_map_says() {
        let mut b = bus();
        b.write32(0x3FFB_0000, 0x1234_5678).unwrap();
        assert_eq!(b.read32(0x3FFB_0000), Ok(0x1234_5678));
        b.write32(0x4008_0000, 0xaabb_ccdd).unwrap();
        assert_eq!(b.read16(0x4008_0002), Ok(0xaabb));
        // RTC fast memory is one array on both buses
        b.write8(0x3FF8_0010, 0x5a).unwrap();
        assert_eq!(b.read8(0x400C_0010), Ok(0x5a));
        assert_eq!(b.write32(0x4000_0000, 0), Err(Fault::Prohibited), "mask ROM");
        b.load_bytes(0x4000_0400, &[1, 2, 3, 4]).unwrap();
        assert_eq!(b.fetch(0x4000_0400), Ok([1, 2, 3, 4]));
        assert_eq!(b.read32(0x3F40_0000), Err(Fault::Unmapped), "nothing mapped yet");
    }

    #[test]
    fn the_mmu_maps_flash_and_psram_pages() {
        let mut b = bus();
        b.flash[0x1_0000 + 0x20] = 0x77;
        b.write32(MMU_TABLE, 1).unwrap();                                   // DROM page 0 -> flash page 1
        assert_eq!(b.read8(0x3F40_0020), Ok(0x77));
        b.flash[0x2_0000 + 0x100] = 0x99;
        b.write32(MMU_TABLE + 4 * (64 + 13), 2).unwrap();                   // 0x400D_0000 -> flash page 2
        assert_eq!(b.fetch(0x400D_0100).unwrap()[0], 0x99);
        assert_eq!(b.write8(0x3F40_0020, 0), Err(Fault::Prohibited), "flash is read-only through the cache");
        b.write32(MMU_TABLE + 4 * MMU_PSRAM_FIRST as u32, 3).unwrap();      // first 32 KiB of the window -> PSRAM page 3
        b.write32(0x3F80_0004, 0xcafe_f00d).unwrap();
        assert_eq!(u32::from_le_bytes(b.psram[3 * 0x8000 + 4..3 * 0x8000 + 8].try_into().unwrap()), 0xcafe_f00d);
        assert_eq!(b.read32(0x3F80_8000), Err(Fault::Unmapped), "the next page is not mapped");
        // remapping takes effect at once
        b.write32(MMU_TABLE, 2).unwrap();
        assert_eq!(b.read8(0x3F40_0100), Ok(0x99));
        assert_eq!(b.read32(MMU_TABLE), Ok(2));
    }

    #[test]
    fn peripherals_answer_on_both_buses_and_bytes_work() {
        let mut b = bus();
        b.write32(0x6000_0000, b'A' as u32).unwrap();                       // UART0 FIFO through the AHB alias
        b.write8(0x3FF4_0000, b'B').unwrap();
        assert_eq!(b.periph.uart[0].u.tx_out, b"AB");
        assert_eq!(b.read32(0x3FF5_A00C).unwrap() >> 15 & 1, 1);
        assert_eq!(b.read8(0x3FF5_A005), Ok(0), "second byte of the MAC word");
    }

    /// A descriptor at the top of the address space: its words and its buffer wrap around the
    /// 32-bit bus as the hardware's address adders do, instead of overflowing.
    #[test]
    fn descriptor_addresses_wrap_at_the_top_of_memory() {
        let mut b = bus();
        assert!(b.dma_gather(0xffff_fffc, 16).len() <= 16);
        b.dma_scatter(0xffff_fff8, &[1, 2, 3]);
        let _ = b.read16(0xffff_ffff);
        let _ = b.write16(0xffff_ffff, 0);
    }

    #[test]
    fn dma_chains_are_gathered_and_scattered() {
        let mut b = bus();
        let (d0, d1, buf0, buf1) = (0x3FFB_1000u32, 0x3FFB_100cu32, 0x3FFB_2000u32, 0x3FFB_3000u32);
        b.guest_write(buf0, &[1, 2, 3]);
        b.guest_write(buf1, &[4, 5]);
        for (d, len, buf, next, eof) in [(d0, 3u32, buf0, d1, 0u32), (d1, 2, buf1, 0, 1)] {
            b.write32(d, 64 | (len << 12) | (eof << 30) | (1 << 31)).unwrap();
            b.write32(d + 4, buf).unwrap();
            b.write32(d + 8, next).unwrap();
        }
        assert_eq!(b.dma_gather(d0, 100), [1, 2, 3, 4, 5]);
        b.write32(d0, 4 | (1 << 31)).unwrap();                              // receive: 4 bytes of room, then d1
        b.write32(d1, 4 | (1 << 31)).unwrap();
        b.dma_scatter(d0, &[9, 8, 7, 6, 5]);
        assert_eq!(b.guest_read(buf0, 4), [9, 8, 7, 6]);
        assert_eq!(b.guest_read(buf1, 1), [5]);
        assert_eq!((b.read32(d0).unwrap(), b.read32(d1).unwrap()), (4 | (4 << 12), 4 | (1 << 12) | (1 << 30)));
    }

    #[test]
    fn i2s_hands_a_sent_descriptor_back_when_auto_write_back_is_on() {
        let mut b = bus();
        let (d0, d1, buf) = (0x3FFB_1000u32, 0x3FFB_100cu32, 0x3FFB_2000u32);
        for (d, next) in [(d0, d1), (d1, 0)] {
            b.write32(d, 64 | (64 << 12) | (1 << 30) | (1 << 31)).unwrap();
            b.write32(d + 4, buf).unwrap();
            b.write32(d + 8, next).unwrap();
        }
        const I2S1: u32 = 0x3FF6_D000;
        b.write32(I2S1 + 0xac, 39 | (1 << 8) | (16 << 14)).unwrap();        // 160 MHz / (39 + 1/16)
        b.write32(I2S1 + 0xb0, 4 | (16 << 12)).unwrap();                    // BCK = / 4, 16 bits: 32 kHz frames
        b.write32(I2S1 + 0x30, (d0 & 0xf_ffff) | (1 << 29)).unwrap();       // OUT_LINK: address, start
        assert_eq!(b.read32(I2S1 + 0xbc).unwrap() & 1, 1, "idle before TX_START");
        b.write32(I2S1 + 0x08, 1 << 4).unwrap();                            // TX_START
        assert_eq!(b.read32(I2S1 + 0xbc).unwrap() & 1, 0, "TX_IDLE clears while there is data to send");
        b.i2s_transmit(1, 64);
        assert_ne!(b.read32(d0).unwrap() & (1 << 31), 0, "without OUT_AUTO_WRBACK the descriptor is left alone");
        b.write32(I2S1 + 0x60, 1 << 6).unwrap();
        b.i2s_transmit(1, 64);
        assert_eq!(b.read32(d1).unwrap(), 64 | (64 << 12) | (1 << 30), "owner cleared, the rest kept");
        assert_ne!(b.periph.i2s[1].int_raw & i2s::INT_OUT_TOTAL_EOF, 0);
        assert_eq!(b.read32(I2S1 + 0xbc).unwrap() & 1, 1, "and is back when the chain has been sent");
    }

    /// esp32-camera's I2S camera path (target/esp32/ll_cam.c): `ll_cam_config` puts I2S0 in
    /// camera slave mode with SM_0A00_0B00 sampling, `ll_cam_set_pin` routes VSYNC (here GPIO 6)
    /// to I2S0I_V_SYNC and takes its rising edge as an interrupt, `ll_cam_start` sets RXEOF_NUM to
    /// a half buffer, starts the in-link and the receiver.
    #[test]
    fn i2s0_in_camera_mode_takes_a_frame_after_vsync() {
        #[derive(emu_snap::Snap)]
        struct Cam;
        impl esp_soc::board::BoardModel for Cam {
            fn name(&self) -> &'static str { "cam" }
            fn camera_frame(&mut self) -> Option<(u32, u32, std::sync::Arc<Vec<u8>>)> { Some((4, 2, std::sync::Arc::new((1..=16).collect()))) }
        }
        let mut b = bus();
        b.board = Box::new(Cam);
        const I2S0: u32 = 0x3FF4_F000;
        b.write32(I2S0 + 0x08, 1 << 7).unwrap();                            // CONF: RX_SLAVE_MOD
        b.write32(I2S0 + 0xa8, (1 << 5) | 1).unwrap();                      // CONF2: LCD_EN, CAMERA_EN
        b.write32(I2S0 + 0x20, (1 << 12) | (3 << 16) | (1 << 20)).unwrap();  // FIFO_CONF: DSCR_EN, RX_FIFO_MOD 3, FORCE_EN
        b.periph.gpio.g.func_in_sel[periph::SIG_I2S0I_V_SYNC as usize] = 6 | 0x80;
        b.periph.gpio.g.pin[6] = 1 << 7;                                    // GPIO_PIN_INTR_POSEDGE
        // two descriptors of 32 bytes (8 FIFO words, 8 camera bytes each); EOF every 8 words
        let (d0, d1, buf) = (0x3FFB_1000u32, 0x3FFB_100Cu32, 0x3FFB_2000u32);
        for (i, (d, next)) in [(d0, d1), (d1, 0)].into_iter().enumerate() {
            b.write32(d, 32 | (1 << 31)).unwrap();
            b.write32(d + 4, buf + 32 * i as u32).unwrap();
            b.write32(d + 8, next).unwrap();
        }
        b.write32(I2S0 + 0x24, 8).unwrap();                                 // RXEOF_NUM
        b.write32(I2S0 + 0x14, i2s::INT_IN_SUC_EOF).unwrap();
        b.write32(I2S0 + 0x34, (d0 & 0xf_ffff) | (1 << 29)).unwrap();       // IN_LINK start
        b.write32(I2S0 + 0x08, (1 << 7) | (1 << 5)).unwrap();               // RX_START
        assert!(b.periph.i2s[0].camera_mode());
        // the first frame period ends: VSYNC rises, then falls
        let period = CPU_HZ / 10;
        for _ in 0..(period / 1000 + 2) { b.i2s_step(1000); if b.periph.i2s[0].camera.vsync { break; } }
        assert!(b.periph.gpio.g.level(6) && b.periph.gpio.g.status & (1 << 6) != 0, "VSYNC high on GPIO 6, its rising edge latched");
        for _ in 0..(period * 9 / 10 / 1000) { b.i2s_step(1000); }
        assert!(!b.periph.gpio.g.level(6), "VSYNC low again before the data");
        let got = b.guest_read(buf, 64);
        let bytes: Vec<u8> = got.chunks(4).map(|w| w[2]).collect();
        assert_eq!(bytes, (1..=16).collect::<Vec<u8>>(), "each camera byte in bits 23:16 of its own word");
        assert_eq!(b.read32(d0).unwrap(), 32 | (32 << 12) | (1 << 30), "length written back, EOF after 8 words");
        assert_ne!(b.periph.i2s[0].int_raw & i2s::INT_IN_SUC_EOF, 0);
        assert_eq!(b.read32(I2S0 + 0x3c).unwrap(), d1, "IN_EOF_DES_ADDR: the last descriptor that ended in EOF");
        assert_eq!(b.periph.i2s[0].camera.delivered, 16);
    }

    /// An I2S amplifier on the data pin, as ESP-IDF sets up standard transmit: `i2s_set_pin`
    /// routes I2SnO_DATA_OUT23 to the pin through the GPIO matrix (`data_out_sig`), the clocks
    /// give 44.1 kHz 16-bit stereo, the out-link starts and TX_START is set.
    #[test]
    fn i2s_transmit_reaches_the_amplifier_on_the_routed_data_pin() {
        type Played = std::sync::Arc<std::sync::Mutex<Vec<(u8, u32, u8, Vec<i16>)>>>;
        #[derive(emu_snap::Snap)]
        struct Amp(Played);
        impl esp_soc::board::BoardModel for Amp {
            fn name(&self) -> &'static str { "amp" }
            // the amplifier on GPIO25 plays at half volume; nothing listens on other pins
            fn i2s_output(&mut self, pin: u8, rate: u32, channels: u8, samples: &mut [i16]) {
                self.0.lock().unwrap().push((pin, rate, channels, samples.to_vec()));
                if pin == 25 { for s in samples { *s /= 2; } }
            }
        }
        let played = Played::default();
        let mut b = bus();
        b.board = Box::new(Amp(played.clone()));
        let (desc, buf) = (0x3FFB_3000u32, 0x3FFB_3100u32);
        let sent: [i16; 8] = [1000, -1000, 2000, -2000, 3000, -3000, 4000, -4000];
        for (k, v) in sent.iter().enumerate() { b.write16(buf + 2 * k as u32, *v as u16).unwrap(); }
        b.write32(desc, (1 << 31) | (1 << 30) | (16 << 12) | 16).unwrap();
        b.write32(desc + 4, buf).unwrap();
        b.write32(desc + 8, 0).unwrap();
        let start = |b: &mut SocBus, base: u32| {
            b.write32(base + 0xac, 14 | (10 << 8) | (58 << 14) | (1 << 20)).unwrap();      // CLKM: 160 MHz / (14 + 10/58)
            b.write32(base + 0xb0, 8 | (8 << 6) | (16 << 12) | (16 << 18)).unwrap();       // BCK / 8, 16 bits
            b.write32(base + 0x20, 0x1820).unwrap();                                       // FIFO_CONF: 16-bit dual
            b.write32(base + 0x30, (1 << 29) | (desc & 0xf_ffff)).unwrap();                // OUT_LINK start
            b.write32(base + 0x08, 1 << 4).unwrap();                                       // TX_START
        };
        const I2S0: u32 = 0x3FF4_F000;
        const I2S1: u32 = 0x3FF6_D000;
        b.write32(0x3FF4_4530 + 4 * 25, i2s::SIG_DATA_OUT[0]).unwrap();                    // GPIO_FUNC25_OUT_SEL
        start(&mut b, I2S0);
        b.i2s_step(1000);
        assert_eq!(played.lock().unwrap().as_slice(), [(25, 44_100, 2, sent.to_vec())], "the frames as the buffer holds them, left first");
        assert_eq!(esp_soc::SocBus::take_audio(&mut b), Some((sent.map(|v| v / 2).to_vec(), 44_100, 2)), "the host hears the amplifier");
        assert_eq!(esp_soc::SocBus::take_audio(&mut b), None, "once");
        assert_ne!(b.periph.i2s[0].int_raw & i2s::INT_OUT_EOF, 0);
        // I2S1 on a pin of its own; I2S0's routing does not carry it
        played.lock().unwrap().clear();
        b.write32(0x3FF4_4530 + 4 * 22, i2s::SIG_DATA_OUT[1]).unwrap();
        b.write32(desc, (1 << 31) | (1 << 30) | (16 << 12) | 16).unwrap();
        start(&mut b, I2S1);
        b.i2s_step(1000);
        assert_eq!(played.lock().unwrap().iter().map(|p| p.0).collect::<Vec<_>>(), [22]);
        assert_eq!(b.periph.i2s[1].pcm, sent, "nothing on GPIO22 changes the sound");
        // LCD mode (and with it the built-in DAC) and PDM transmit put no serial frames on the pin
        for (off, v) in [(0xa8, 1 << 5), (0xb4, 0x0152_0521)] {
            played.lock().unwrap().clear();
            let mut b = bus();
            b.board = Box::new(Amp(played.clone()));
            for (k, s) in sent.iter().enumerate() { b.write16(buf + 2 * k as u32, *s as u16).unwrap(); }
            b.write32(desc, (1 << 31) | (1 << 30) | (16 << 12) | 16).unwrap();
            b.write32(desc + 4, buf).unwrap();
            b.write32(0x3FF4_4530 + 4 * 25, i2s::SIG_DATA_OUT[0]).unwrap();
            b.write32(I2S0 + off, v).unwrap();
            start(&mut b, I2S0);
            b.i2s_step(1000);
            assert!(played.lock().unwrap().is_empty(), "register {off:#x}");
            assert_eq!(b.periph.i2s[0].pcm, sent);
        }
    }

    #[test]
    fn a_timer_alarm_reaches_the_interrupt_lines_on_time() {
        let mut b = bus();
        b.write32(0x3ff4_8070, 1 << 27).unwrap(); b.write32(0x3ff0_003c, 2).unwrap();   // the CPU at 240 MHz
        b.write32(0x3FF0_0104 + 4 * 14, 9).unwrap();                        // TG0_T0 -> CPU interrupt 9 on the PRO CPU
        b.write32(0x3FF5_F010, 1000).unwrap();                              // alarm at 1000 ticks
        b.write32(0x3FF5_F098, 1).unwrap();
        b.write32(0x3FF5_F000, (1 << 31) | (1 << 30) | (2 << 13) | (1 << 10)).unwrap();
        b.irq_dirty = false;
        let mut fired_at = None;
        for step in 0..2000u64 {
            if b.tick(8) != 0 { b.periph.lines_dirty(); if b.periph.cpu_lines_both().0 & (1 << 9) != 0 { fired_at = Some((step + 1) * 8); break; } b.irq_dirty = false; }
        }
        let at = fired_at.expect("the alarm fired");
        assert!((6000..=6000 + 16).contains(&at), "1000 ticks × divider 2 × 3 CPU cycles, got {at}");
    }
}
