//! ESP32-S3 peripherals. The IP shared with other chips lives in `esp-periph`; here are the
//! S3-only blocks (interrupt matrix, WiFi MAC, GP-SPI, LCD_CAM, EXTMEM, WDEV, regi2c, the USB
//! OTG controller behind its wrapper and the PHY switch) and
//! the `Peripherals` set whose one table (`ENTRIES`) drives dispatch, sources, ticks and deadlines.
use emu_core::{ClockDomain, ClockTree};
use esp_periph::{fabric::{Clocks, Fabric, Part}, pcnt::Pcnt, rtc_io::{self, RtcIo}, sleep::{self, Sleep, Woke}, GpSpi, Ledc, LedcLayout, Mcpwm};
use esp_periph::{device_set, mmio, Device, DeviceSet, Dispatch, Misc, WriteEffect};
pub use esp_periph::{read_desc, reset_cause_name, Aes, DirtyMem, DmaDesc, Efuse, Gdma, GdmaInCh, GdmaOutCh, Gpio, I2s, RegRam, Rmt, RmtTxCh, Rsa, RtcCntl, Sha, SpiMem, SystemRegs, Systimer, Timer, TimerGroup, Uart, UartLayout, UsbSerialJtag,
                    APB_HZ, DMA_ADDR_BASE, GDMA_CHANNELS, GDMA_CH_STRIDE, RMT_MEM_WORDS, RST_POWERON, RST_RTCWDT_CPU, RST_RTCWDT_RTC, RST_RTCWDT_SYS, RST_SW_CPU, RST_SW_SYS, RTC_SLOW_HZ, SYSTIMER_HZ, XTAL_HZ};
use std::collections::HashMap;

pub const PERIPH_BASE: u32 = 0x6000_0000;
pub const PERIPH_END: u32 = 0x600D_0000;

// interrupt sources (soc/interrupts.h, with the enum's explicit gaps)
/// ETS_RWBLE_INTR_SOURCE (ESP-IDF v5.5 soc/esp32s3/include/soc/interrupts.h)
pub const SRC_RWBLE: usize = 8;
pub const SRC_GPIO: usize = 16;
pub const SRC_UART0: usize = 27;
pub const SRC_UART1: usize = 28;
pub const SRC_UART2: usize = 29;
pub const SRC_SPI2: usize = 21;
pub const SRC_SPI3: usize = 22;
/// SIG_IN_FUNC208_IDX .. 212: input signals the matrix passes to the output of the same number
pub const SIG_IN_FUNC208: u32 = 208;
pub const SRC_PWM0: usize = 31;
pub const SRC_PWM1: usize = 32;
pub const SRC_LEDC: usize = 35;
pub const SRC_PCNT: usize = 41;
/// ETS_SDIO_HOST_INTR_SOURCE (IDF soc/esp32s3/include/soc/interrupts.h)
pub const SRC_SDIO_HOST: usize = 30;
pub const SRC_AES: usize = 77;
pub const SRC_LCD_CAM: usize = 24;
pub const SRC_I2S0: usize = 25;
pub const SRC_I2S1: usize = 26;
pub const SRC_RMT: usize = 40;
pub const SRC_I2C0: usize = 42;
pub const SRC_I2C1: usize = 43;
pub const SRC_TG0_T0: usize = 50;
pub const SRC_TG0_T1: usize = 51;
pub const SRC_TG0_WDT: usize = 52;
pub const SRC_TG1_T0: usize = 53;
pub const SRC_TG1_T1: usize = 54;
pub const SRC_TG1_WDT: usize = 55;
pub const SRC_SYSTIMER_T0: usize = 57;
pub const SRC_SYSTIMER_T1: usize = 58;
pub const SRC_SYSTIMER_T2: usize = 59;
pub const SRC_DMA_IN_CH0: usize = 66;
pub const SRC_DMA_OUT_CH0: usize = 71;
pub const SRC_FROM_CPU0: usize = 79;
pub const SRC_USB: usize = 38;
pub const SRC_USB_SERIAL_JTAG: usize = 96;
pub const NUM_SOURCES: usize = 99;

pub const CPU_HZ: u64 = 240_000_000;

// ------------------------------------------------------------------ Interrupt matrix
/// `status` is the live source state, refreshed by `Peripherals::pre_access` before a read.
#[derive(emu_snap::Snap)]
pub struct IntMatrix { pub map: [[u32; NUM_SOURCES]; 2], ram: RegRam, pub status: [u32; 4] }
impl Default for IntMatrix { fn default() -> Self { Self::new() } }

impl IntMatrix {
    pub fn new() -> Self { IntMatrix { map: [[6; NUM_SOURCES]; 2], ram: RegRam::new(), status: [0; 4] } }
    pub fn read(&self, off: u32) -> u32 { let status = &self.status;
        let (core, o) = if off >= 0x800 { (1usize, off - 0x800) } else { (0usize, off) };
        let idx = (o >> 2) as usize;
        if idx < NUM_SOURCES { return self.map[core][idx]; }
        match o { 0x18c => status[0], 0x190 => status[1], 0x194 => status[2], 0x198 => status[3], 0x7fc => 0x2007210, _ => self.ram.fallback_read(off) }
    }
    pub fn write(&mut self, off: u32, v: u32) {
        let (core, o) = if off >= 0x800 { (1usize, off - 0x800) } else { (0usize, off) };
        let idx = (o >> 2) as usize;
        if idx < NUM_SOURCES { self.map[core][idx] = v & 0x1f; } else { self.ram.fallback_write(off, v); }
    }
}

/// The status code of a transmission that was not acknowledged (`lmacProcessTxComplete`).
pub const TX_ACK_TIMEOUT: u32 = 5;

pub const SRC_RSA: usize = 76;
// ------------------------------------------------------------------ WiFi MAC (blocks 0x33/0x34)
pub const SRC_WIFI_MAC: usize = 0;
/// The 802.11 MAC the closed `libpp`/`libnet80211` drive. Undocumented by Espressif; the register
/// layout matches the classic ESP32's as reverse-engineered by esp32-open-mac (0x3ff73000 there,
/// 0x60033000 here). Modelled from the blob's own accesses — see docs/wifi-plan.md.
///   TX: 5 slots; slot n has TX_CONFIG at 0xd1c-8n and PLCP0 at 0xd20-8n; PLCP0 = (desc & 0xfffff) | 0x600000,
///       bits 31:30 start the transmission. Completion: TXQ_STATE_COMPLETE (0xcc8) bit n, cleared via 0xcc4;
///       DMA_INT_STATUS (0xc48) bit 7, cleared via 0xc4c.
///   RX: descriptor ring base at 0x088 (dma_list_item: size:12 length:12 _:6 has_data:1 owner:1, packet, next).
#[derive(emu_snap::Snap)]
pub struct WifiMac { pub ram: RegRam, pub ram2: RegRam,
                     /// block 0x35's registers (its timers), apart from block 0x34's
                     pub ram3: RegRam, pub log: bool,
                     /// TSF: 1 MHz counter (offset applied to the CPU cycle clock), latched into WDEV 0x18/0x1c
                     pub tsf_offset: i64, pub tsf_latched: u64, pub now_cycles: u64,
                     /// the power-management timers of block 0x35: TBTT and TSF timer interrupts
                     pub pm: MacPmTimers,
                     /// interrupt events (0xc3c; cleared by writing 0xc40): bit 7 = TX complete, bits 14/24 = RX data (libpp wDev_ProcessFiq)
                     pub events: u32, pub pwr_events: u32,
                     /// per-queue completion bitmap (0xca8 bits 10:0, cleared via 0xca4)
                     pub txq_complete: u32, pub txq_error: u32,
                     pub tx_pending: Vec<(u8, u32)>,
                     /// transmissions on the air: (µs the exchange ends, queue)
                     pub tx_completing: Vec<(u64, u8, world::TxOutcome)>,
                     /// RX descriptor ring: base written by the driver (0x088), the descriptor the hardware fills next, the last one filled
                     pub rx_base: u32, pub rx_next: u32, pub rx_last: u32,
                     /// the descriptor the hardware filled last, 0 before the first
                     pub rx_filled_desc: u32,
                     /// the air: the access point, the network and the counts, shared with the other chips
                     pub air: world::wifi::Station }
impl Default for WifiMac { fn default() -> Self { Self::new() } }

impl WifiMac {
    pub fn new() -> Self { WifiMac { ram: RegRam::new(), ram2: RegRam::new(), ram3: RegRam::new(), log: false, tsf_offset: 0, tsf_latched: 0, now_cycles: 0, pm: MacPmTimers::default(), rx_base: 0, rx_next: 0, rx_last: 0, events: 0, pwr_events: 0, txq_complete: 0, txq_error: 0, tx_pending: Vec::new(), tx_completing: Vec::new(), rx_filled_desc: 0, air: Default::default() } }
    pub fn irq(&self) -> bool { self.events != 0 || self.pwr_events != 0 }
    /// TX queue n has its PLCP0 register at 0xd08 - 8n (hal_mac_txq_enable: (0x0c0067a1 - n) << 3).
    /// Eleven, as on the C3 (`esp32c3::wifi`): a twelfth would be the state and clear registers
    /// at 0xcb0 and 0xca8, and its PLCP1 and result words would lie outside their block.
    fn txq_of(off: u32) -> Option<u8> { if off <= 0xd08 && (0xd08 - off).is_multiple_of(8) && (0xd08 - off) / 8 < 11 { Some(((0xd08 - off) / 8) as u8) } else { None } }
    /// Block 0x34 words of a queue the model uses: its TX configuration (0x2f8 - 76n, the rate)
    /// and its result word (0x320 - 76n, written by `tx_done`).
    fn tx_word(off: u32) -> bool { [0x2f8u32, 0x320].iter().any(|&b| off <= b && (b - off) % 76 == 0 && (b - off) / 76 < 11) }
    pub fn read(&mut self, block: u32, off: u32) -> u32 {
        let v = match (block, off) {
            (0x33, 0xd14) => self.ram.read(off) | 1,                 // hal_init: writes bit 1, waits for bit 0
            (0x33, 0xc3c) => self.events,
            (0x33, 0x088) => self.rx_base & 0xf_ffff, (0x33, 0x08c) => self.rx_next & 0xf_ffff, (0x33, 0x090) => self.rx_last,
            (0x33, 0xca8) => self.txq_error & 0x7ff,                 // txq state types 0/1 (errors/collisions)
            (0x33, 0xcb0) => self.txq_complete & 0xf,                    // txq state type 2: completed queues
            (0x35, 0x118) => self.pwr_events,
            (0x35, 0x000) => self.now_us() as u32,                     // hal_now: the MAC's free-running µs counter
            (0x35, 0x18) => self.tsf_latched as u32,
            (0x35, 0x1c) => (self.tsf_latched >> 32) as u32,
            // TSF load values, TBTT starts and TSF controls, the timers, the interrupt enable: kept and used
            (0x35, 0x0c..=0x7b | 0x110) => self.ram3.read(off),
            (0x34, o) if Self::tx_word(o) => self.ram2.read(off),
            (0x35, _) => self.ram3.fallback_read(off),
            (0x33, _) => self.ram.fallback_read(off),
            (_, _) => self.ram2.fallback_read(off),
        };
        if self.log { eprintln!("[wifi] rd {:#x}+{:#05x} -> {:#010x}", block, off, v); }
        v
    }
    pub fn write(&mut self, block: u32, off: u32, v: u32) {
        if self.log { eprintln!("[wifi] wr {:#x}+{:#05x} <- {:#010x}", block, off, v); }
        match (block, off) {
            (0x33, 0xc40) => { self.events &= !v; }
            (0x33, 0x088) => {
                // BASE_RX_DSCR: where the hardware restarts when the ring runs dry. Software rewrites it
                // every time it recycles descriptors, but that must NOT rewind the hardware's current
                // pointer — doing so re-delivers into descriptors the stack has already moved past.
                self.rx_base = DMA_ADDR_BASE | (v & 0xf_ffff);
                if self.rx_next == 0 { self.rx_next = self.rx_base; }
                self.ram.write(off, v);
            }
            (0x33, 0x084) => {
                // DSCR_RELOAD: software has appended recycled descriptors and asks the hardware to
                // re-read the chain.
                // Measured against the blob: rewinding here makes every second frame land in a
                // descriptor the stack has moved past, and it is recycled instead of indicated. The
                // hardware keeps its own pointer; base only matters once the ring has run dry.
                if v & 1 != 0 && self.rx_next == 0 { self.rx_next = self.rx_base; }
                self.ram.write(off, v & !1);
            }
            (0x35, 0x11c) => { self.pwr_events &= !v; }
            (0x35, 0x0c) => {
                let now = self.now_us() as i64;
                if v & 0xf != 0 { self.tsf_latched = (now + self.tsf_offset) as u64; }                            // latch (software clears the bit)
                if v & (0xf << 4) != 0 { let set = (self.ram3.read(0x10) as u64) | ((self.ram3.read(0x14) as u64) << 32); self.tsf_offset = set as i64 - now; }   // load
                for n in 0..4 { if v & (0x100 << n) != 0 { self.pm.load_tbtt(n, &self.ram3, self.tsf()); } }
                // the load strobes clear themselves: software ORs into what it reads and never clears them
                // (`hal_set_sta_tbtt`, `tsf_hal_set_tbtt_start_time`), so a kept bit would load again
                self.ram3.write(off, v & !0xff0);
            }
            (0x35, 0x5c..=0x7b) => { self.ram3.write(off, v); self.pm.timer_fired[((off - 0x5c) / 8) as usize] = false; }
            (0x33, 0xca4) => { self.txq_error &= !(v & 0x7ff); }
            (0x33, 0xcac) => { self.txq_complete &= !(v & 0xf); }
            (0x33, o) if Self::txq_of(o).is_some() => {                                   // MAC_TX_PLCP0[queue]
                self.ram.write(off, v);
                if v & (1 << 31) != 0 { let q = Self::txq_of(o).unwrap(); self.tx_pending.push((q, DMA_ADDR_BASE | (v & 0xf_ffff))); }
            }
            (0x33, 0xd14) => self.ram.write(off, v),
            (0x33, _) => self.ram.fallback_write(off, v),
            (0x35, 0x10 | 0x14 | 0x20..=0x57 | 0x110) => self.ram3.write(off, v),
            (0x34, o) if Self::tx_word(o) => self.ram2.write(off, v),
            (0x35, _) => self.ram3.fallback_write(off, v),
            (_, _) => self.ram2.fallback_write(off, v),
        }
    }
    pub fn now_us(&self) -> u64 { self.now_cycles / (CPU_HZ / 1_000_000) }
    /// The station's TSF now.
    pub fn tsf(&self) -> u64 { (self.now_us() as i64 + self.tsf_offset) as u64 }
    /// Raise the TBTT and TSF timer interrupts that are due.
    fn pm_step(&mut self) {
        let raised = self.pm.due(&self.ram3, self.tsf());
        self.pwr_events |= raised & self.ram3.read(0x110);
    }
    /// Hardware finished sending the frame in `queue`; the receiver acknowledged it or not.
    /// The transmission on `queue` is over; `result` is its result word (`world::TxOutcome::result_word`).
    pub fn tx_done(&mut self, queue: u8, result: u32) {
        self.txq_complete |= 1 << queue; self.events |= 1 << 7;
        let o = 0xd08 - 8 * queue as u32; let v = self.ram.read(o); self.ram.write(o, v & !(3 << 30));
        // result word (hal_mac_get_txq_pmd): bits 15:12 = status code. `lmacProcessTxComplete`
        // (libpp lmac.o) dispatches 0 success, 1 RTS error, 2 CTS timeout, 4 TX error, 5 ACK timeout
        // (its jump table); 3 and above 5 assert. Bits 23:16 the ACK's SNR, which the S3's reader
        // takes whatever bit 24 says (it clears that bit, libpp v5.5 `hal_mac_get_txq_pmd`)
        let r = 0x320 - 76 * queue as u32; let w = self.ram2.read(r) & !(0x1ff << 16 | 0xf << 12);
        self.ram2.write(r, w | result);
    }
}

/// The MAC's power-management timers in block 0x35, read off libpp's `tsf_hal_*`, `hal_set_sta_tbtt`,
/// `hal_get_sta_tsf` and `wDev_ProcessFiq` (ESP-IDF v5.5, esp32s3):
/// - `0x0c`: bit n latches TSF n into 0x18/0x1c, bit 4 + n loads it from 0x10/0x14, bit 8 + n loads
///   TBTT n's start from 0x20 (its low 26 bits);
/// - TSF n's control at 0x28 + 12n (bit 31 TSF on, bit 26 TBTT on), its TBTT interval in TU (bits
///   15:0) and early time in µs (31:16) at 0x30 + 12n;
/// - timer n: control at 0x5c + 8n (bit 31 on), target at 0x60 + 8n;
/// - 0x110 interrupt enable, 0x118 status (`hal_pwr_interrupt_get_event`), 0x11c clear: TBTT n is
///   bit 4 - n, timer n bit 8 - n (`wDev_ProcessFiq` hands bits 1-4 to `wdev_process_tbtt` and bits
///   5-8 to `wdev_process_tsf_timer`).
///
/// Guesses: the TBTT interrupt comes its early time before the TBTT (the power manager wakes the
/// radio for the beacon with it); the model keeps one TSF, which every TSF index reads and loads; a
/// timer compares its target with that TSF's low 32 bits and fires once per arming.
#[derive(Default, Clone, emu_snap::Snap)]
pub struct MacPmTimers {
    /// TSF value of each TBTT's next interrupt (None: no start loaded)
    tbtt_next: [Option<u64>; 4],
    /// a timer that fired stays quiet until it is armed again
    timer_fired: [bool; 4],
}

impl MacPmTimers {
    fn interval(ram: &RegRam, n: usize) -> (u64, u64) {
        let r = ram.read(0x30 + 12 * n as u32);
        ((r & 0xffff) as u64 * 1024, (r >> 16) as u64)
    }
    fn tbtt_on(ram: &RegRam, n: usize) -> bool { ram.read(0x28 + 12 * n as u32) & (1 << 31 | 1 << 26) == 1 << 31 | 1 << 26 }
    /// TBTT n's start was loaded: its next interrupt is the first TBTT after `tsf` less the early time.
    fn load_tbtt(&mut self, n: usize, ram: &RegRam, tsf: u64) {
        let (interval, early) = Self::interval(ram, n);
        if interval == 0 { self.tbtt_next[n] = None; return; }
        // the register holds the start's low 26 bits: take the start nearest to the TSF
        const SPAN: i64 = 1 << 26;
        let mut start = ((tsf as i64) & !(SPAN - 1)) | (ram.read(0x20) as i64 & (SPAN - 1));
        if start - tsf as i64 > SPAN / 2 { start -= SPAN; } else if (tsf as i64) - start > SPAN / 2 { start += SPAN; }
        let first = start - early as i64;
        let next = if first > tsf as i64 { first } else { first + ((tsf as i64 - first) / interval as i64 + 1) * interval as i64 };
        self.tbtt_next[n] = Some(next.max(0) as u64);
    }
    /// The interrupts due at `tsf` (status bits), advancing what fired.
    fn due(&mut self, ram: &RegRam, tsf: u64) -> u32 {
        let mut bits = 0;
        for n in 0..4 {
            if let Some(t) = self.tbtt_next[n] {
                if t <= tsf {
                    let (interval, _) = Self::interval(ram, n);
                    if interval == 0 { self.tbtt_next[n] = None; continue; }
                    self.tbtt_next[n] = Some(t + ((tsf - t) / interval + 1) * interval);
                    if Self::tbtt_on(ram, n) { bits |= 0x10 >> n; }
                }
            }
            if !self.timer_fired[n] && ram.read(0x5c + 8 * n as u32) & (1 << 31) != 0
                && (tsf as u32).wrapping_sub(ram.read(0x60 + 8 * n as u32)) as i32 >= 0 {
                self.timer_fired[n] = true;
                bits |= 0x100 >> n;
            }
        }
        bits
    }
    /// µs until the next interrupt.
    fn next_us(&self, ram: &RegRam, tsf: u64) -> Option<u64> {
        let mut best: Option<u64> = None;
        let mut take = |d: u64| best = Some(best.map_or(d, |b| b.min(d)));
        for n in 0..4 {
            if let Some(t) = self.tbtt_next[n] { take(t.saturating_sub(tsf)); }
            if !self.timer_fired[n] && ram.read(0x5c + 8 * n as u32) & (1 << 31) != 0 {
                let d = ram.read(0x60 + 8 * n as u32).wrapping_sub(tsf as u32) as i32;
                take(d.max(0) as u64);
            }
        }
        best
    }
}

// ------------------------------------------------------------------ LCD_CAM (camera side)
/// LCD_CAM captures sensor frames through GDMA trigger 5 while CAM_START is set.
/// The sensor frame clock and VSYNC continue while capture is stopped.
#[derive(emu_snap::Snap)]
pub struct LcdCam { pub ram: RegRam, cam_ctrl: u32, pub cam_ctrl1: u32, pub int_raw: u32, int_ena: u32, running: bool,
                    pub frame_cycles: u64, pub acc: u64, pub frames: u64, pub dropped: u64,
                    // LCD side (RGB / DPI mode): the panel is refreshed from a GDMA out-channel on trigger 5
                    pub lcd_clock: u32, pub lcd_user: u32, pub lcd_ctrl: u32, pub lcd_ctrl1: u32, pub lcd_acc: u64, pub lcd_blank: u64, pub lcd_frames: u64, pub lcd_line: Vec<u8>, pub lcd_fifo: std::collections::VecDeque<u8>, pub lcd_log: bool,
                    cam_frame: Option<std::sync::Arc<Vec<u8>>>, cam_active: bool, cam_clock_active: bool,
                    clock_enabled: bool, pub frame_dropped: bool, pub frame_start: u64,
                    /// bytes of sensor data handed to GDMA: in all, and of the frame now on the bus
                    pub delivered: u64, pub frame_delivered: u64,
                    /// i80 (8080) mode: LCD_START written with RGB mode off, waiting for the bus to run
                    /// the transaction; when the running one ends (TRANS_DONE); transactions run
                    pub i80_start: bool, pub i80_until: Option<u64>, pub i80_transfers: u64,
                    /// an always-out data phase on a circular descriptor chain is streaming: the bus
                    /// cycle its first word goes out, the words sent since, and the pins they reach
                    pub i80_stream: bool, pub stream_start: u64, pub stream_words: u64, pub stream_pins: esp_soc::board::I80Pins }
impl Default for LcdCam { fn default() -> Self { Self::new() } }

impl LcdCam {
    pub fn new() -> Self { LcdCam { ram: RegRam::new(), cam_ctrl: 0, cam_ctrl1: 0, int_raw: 0, int_ena: 0, running: false, cam_active: false, cam_clock_active: false, cam_frame: None, clock_enabled: false, frame_dropped: false, frame_start: 0, delivered: 0, frame_delivered: 0, frame_cycles: CPU_HZ / 10, acc: 0, frames: 0, dropped: 0,
                                    lcd_clock: 0, lcd_user: 0, lcd_ctrl: 0, lcd_ctrl1: 0, lcd_acc: 0, lcd_blank: 0, lcd_frames: 0, lcd_line: Vec::new(), lcd_fifo: std::collections::VecDeque::new(), lcd_log: false,
                                    i80_start: false, i80_until: None, i80_transfers: 0,
                                    i80_stream: false, stream_start: 0, stream_words: 0, stream_pins: esp_soc::board::I80Pins::default() } }
    pub fn irq(&self) -> bool { self.int_raw & self.int_ena != 0 }
    /// LCD RGB mode running: LCD_START (USER bit 27) with LCD_RGB_MODE_EN (CTRL bit 31).
    pub fn lcd_running(&self) -> bool { self.lcd_user & (1 << 27) != 0 && self.lcd_ctrl & (1 << 31) != 0 }
    /// An i80 transaction is waiting to run or running.
    pub fn i80_busy(&self) -> bool { self.i80_start || self.i80_until.is_some() || self.i80_stream }
    /// The pixel clock (WR on an i80 bus), Hz: LCD_CLK_SEL picks XTAL (1), PLL_F240M (2) or
    /// PLL_F160M (3) (IDF v5.5 hal/esp32s3/include/hal/lcd_ll.h `lcd_ll_select_clk_src`); the
    /// module clock is that over DIV_NUM + DIV_B / DIV_A, the pixel clock that over CLKCNT_N + 1,
    /// or the module clock itself with CLK_EQU_SYSCLK.
    pub fn pclk_hz(&self) -> f64 {
        let src = match (self.lcd_clock >> 29) & 3 { 1 => 40_000_000f64, 2 => 240_000_000.0, _ => 160_000_000.0 };
        let div_num = ((self.lcd_clock >> 9) & 0xff).max(1) as f64; let div_b = ((self.lcd_clock >> 17) & 0x3f) as f64; let div_a = ((self.lcd_clock >> 23) & 0x3f) as f64;
        let lcd_clk = src / (div_num + if div_a > 0.0 { div_b / div_a } else { 0.0 });
        let n = if self.lcd_clock & (1 << 6) != 0 { 1.0 } else { (self.lcd_clock & 0x3f) as f64 + 1.0 };
        lcd_clk / n
    }
    /// The running i80 transaction is over: LCD_START clears and LCD_TRANS_DONE_INT is raised
    /// (ESP32-S3 TRM, LCD_CAM, "LCD_START ... cleared by hardware after the transaction";
    /// esp_lcd polls the raw-and-enabled bit, esp_lcd_panel_io_i80.c `panel_io_i80_tx_param`).
    pub fn i80_done(&mut self) {
        self.i80_until = None;
        self.lcd_user &= !(1 << 27);
        self.int_raw |= 1 << 1;
        if self.lcd_log { eprintln!("[lcd] i80 transaction done"); }
    }
    /// (active width, active height, bytes per pixel, CPU cycles per frame) from the timing registers.
    pub fn lcd_geometry(&self) -> (u32, u32, u32, u64) {
        // the registers hold (value - 1): lcd_ll_set_horizontal/vertical_timing
        let ha = ((self.lcd_ctrl1 >> 8) & 0xfff) + 1; let ht = ((self.lcd_ctrl1 >> 20) & 0xfff) + 1;
        let va = ((self.lcd_ctrl >> 11) & 0x3ff) + 1; let vt = ((self.lcd_ctrl >> 21) & 0x3ff) + 1;
        let bpp = if self.lcd_user & (1 << 23) != 0 { 2 } else { 1 };
        let pclk = self.pclk_hz().max(1_000_000.0) as u64;
        let frame_px = (ht as u64) * (vt as u64);
        (ha, va, bpp, frame_px * CPU_HZ / pclk)
    }
    /// The part of a frame's cycles after its last active line (VA lines of VT), when the panel
    /// takes no pixels; the horizontal blanking is spread over the active lines.
    pub fn lcd_blanking(&self, frame_cycles: u64) -> u64 {
        let va = ((self.lcd_ctrl >> 11) & 0x3ff) as u64 + 1; let vt = ((self.lcd_ctrl >> 21) & 0x3ff) as u64 + 1;
        frame_cycles * vt.saturating_sub(va) / vt
    }
    pub fn read(&self, off: u32) -> u32 {
        match off { 0x00 => self.lcd_clock, 0x04 => self.cam_ctrl, 0x08 => self.cam_ctrl1, 0x14 => self.lcd_user & !((1 << 20) | (1 << 28)), 0x1c => self.lcd_ctrl, 0x20 => self.lcd_ctrl1,
                    0x64 => self.int_ena, 0x68 => self.int_raw, 0x6c => self.int_raw & self.int_ena, 0x18 => self.ram.read(off), _ => self.ram.fallback_read(off) }
    }
    pub fn write(&mut self, off: u32, v: u32) {
        match off {
            0x00 => self.lcd_clock = v,
            0x14 => { let was = self.lcd_running(); self.lcd_user = v;
                      if v & (1 << 28) != 0 { self.lcd_line.clear(); self.lcd_fifo.clear(); self.lcd_acc = 0; self.lcd_blank = 0; self.i80_start = false; self.i80_until = None; self.i80_stream = false; self.lcd_user &= !(1 << 27); }   // LCD_RESET
                      // LCD_START cleared ends an always-out data phase (LCD_ALWAYS_OUT_EN, IDF v5.5.2
                      // soc/esp32s3/register/soc/lcd_cam_struct.h L131-134); guess: it ends as a
                      // transaction does, with LCD_TRANS_DONE
                      else if self.i80_stream && v & (1 << 27) == 0 { self.i80_stream = false; self.i80_done(); }
                      // LCD_START with RGB mode off: an i80 transaction, run by the bus (it reads GDMA)
                      if v & (1 << 27) != 0 && v & (1 << 28) == 0 && self.lcd_ctrl & (1 << 31) == 0 && !self.i80_busy() { self.i80_start = true; }
                      if !was && self.lcd_running() { self.lcd_line.clear(); self.lcd_acc = 0; self.lcd_blank = 0; }
                      if self.lcd_log { eprintln!("[lcd] USER <- {:#010x} (start {} reset {} update {})", v, v >> 27 & 1, v >> 28 & 1, v >> 20 & 1); } }
            0x18 => { if v & (1 << 27) != 0 { if !self.lcd_running() { self.lcd_fifo.clear(); } if self.lcd_log { eprintln!("[lcd] AFIFO reset"); } } self.ram.write(off, v); }   // LCD_MISC.AFIFO_RESET
            0x1c => self.lcd_ctrl = v, 0x20 => self.lcd_ctrl1 = v,
            0x04 => { self.cam_ctrl = v & !(1 << 4); self.refresh_cam_active(); }                                                                          // CAM_UPDATE (self-clearing)
            0x08 => { self.cam_ctrl1 = v & !(3 << 30); self.running = v & (1 << 29) != 0; if v & (1 << 30) != 0 { self.running = false; self.cam_ctrl1 &= !(1 << 29); } self.refresh_cam_active(); }   // CAM_START / CAM_RESET
            0x64 => { self.int_ena = v; self.refresh_cam_active(); }, 0x70 => self.int_raw &= !v,
            _ => self.ram.fallback_write(off, v),
        }
    }
    /// Cache activity at register/frame changes so idle ticks only read a flag.
    fn refresh_cam_active(&mut self) {
        // IDF v5.5.4 soc/lcd_cam_reg.h: CAM_CLK_SEL bits 29..30, zero disables XCLK.
        self.cam_active = self.clock_enabled && (self.cam_ctrl >> 29) & 3 != 0 && (self.running || self.int_ena & (1 << 2) != 0);
        self.cam_clock_active = self.clock_enabled && (self.cam_ctrl >> 29) & 3 != 0 && (self.cam_active || self.cam_frame.is_some());
    }
    pub fn cam_ctrl(&self) -> u32 { self.cam_ctrl }
    pub fn cam_active(&self) -> bool { self.cam_active }
    pub fn cam_clock_active(&self) -> bool { self.cam_clock_active }
    pub fn running(&self) -> bool { self.running }
    pub fn cam_frame(&self) -> Option<&std::sync::Arc<Vec<u8>>> { self.cam_frame.as_ref() }
    pub fn set_cam_frame(&mut self, frame: Option<std::sync::Arc<Vec<u8>>>) { self.cam_frame = frame; self.frame_start = self.acc; self.refresh_cam_active(); }
    pub fn set_clock_enabled(&mut self, enabled: bool) { self.clock_enabled = enabled; self.refresh_cam_active(); }
    /// Advance the sensor clock independently of CAM_START and CAM_RESET.
    pub fn frame_due(&mut self, cycles: u64) -> bool { self.acc = self.acc.saturating_add(cycles); if self.acc >= self.frame_cycles.max(1) { self.acc %= self.frame_cycles.max(1); true } else { false } }
}

// ------------------------------------------------------------------ EXTMEM (cache controller; MMU table lives in the bus)
#[derive(emu_snap::Snap)]
pub struct Extmem { pub ram: RegRam }
impl Default for Extmem { fn default() -> Self { Self::new() } }

impl Extmem {
    pub fn new() -> Self { Extmem { ram: RegRam::new() } }
    pub fn read(&self, off: u32) -> u32 {
        let v = self.ram.read(off);
        match off {
            0x28 => v | (1 << 3),                 // DCACHE_SYNC_CTRL: SYNC_DONE
            0x88 => v | (1 << 1),                 // ICACHE_SYNC_CTRL: SYNC_DONE
            0x40 | 0x94 => v | (1 << 1),          // *CACHE_PRELOAD_CTRL: PRELOAD_DONE
            0x4c | 0xa0 => v | (1 << 3),          // *CACHE_AUTOLOAD_CTRL: AUTOLOAD_DONE
            0x34 => v | (1 << 1),                 // DCACHE_OCCUPY_CTRL: OCCUPY_DONE
            0x150 | 0x154 => if v & 1 != 0 { v | (1 << 2) } else { v & !(1 << 2) },   // *CACHE_FREEZE: FREEZE_DONE follows FREEZE_ENA
            0x1c | 0x7c => v | (1 << 2),      // *CACHE_LOCK_CTRL: 0x1cONE
            0x130 => 0x1001,                      // CACHE_STATE: icache/dcache idle
            0x3fc => 0x2101070,
            _ => self.ram.fallback_read(off),
        }
    }
    pub fn write(&mut self, off: u32, v: u32) {
        match off {
            0x1c | 0x28 | 0x34 | 0x40 | 0x4c | 0x7c | 0x88 | 0x94 | 0xa0 | 0x150 | 0x154 => self.ram.write(off, v),
            _ => self.ram.fallback_write(off, v),
        }
    }
}

// ------------------------------------------------------------------ WDEV (radio) block: only the hardware RNG register matters to us
#[derive(emu_snap::Snap)]
pub struct Wdev { state: u64, ram: RegRam }
impl Default for Wdev { fn default() -> Self { Self::new() } }

impl Wdev {
    pub fn new() -> Self { Wdev { state: 0x9E37_79B9_7F4A_7C15, ram: RegRam::new() } }
    /// The generator from `seed` (the world's `soc-rng` stream); zero would stay zero.
    pub fn seeded(seed: u64) -> Self { Wdev { state: if seed == 0 { 0x9E37_79B9_7F4A_7C15 } else { seed }, ram: RegRam::new() } }
    /// Go on with `old`'s sequence: a chip reset does not restart the noise source.
    pub fn continue_from(&mut self, old: &Wdev) { self.state = old.state; }
    pub fn read(&mut self, off: u32) -> u32 {
        match off {
            0x7c => { let mut x = self.state; x ^= x << 13; x ^= x >> 7; x ^= x << 17; self.state = x; (x >> 16) as u32 }   // WDEV_RND_REG (xorshift64)
            _ => self.ram.fallback_read(off),
        }
    }
    pub fn write(&mut self, off: u32, v: u32) { self.ram.fallback_write(off, v); }
}

// ------------------------------------------------------------------ S3-only devices as `Device`
impl Device for IntMatrix {
    fn read(&mut self, off: u32) -> u32 { IntMatrix::read(self, off) }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { IntMatrix::write(self, off, v); WriteEffect::INTMAP }
}
/// The MAC spans blocks 0x33..0x35; the table mounts it three times with `delta` = block index << 12.
impl Device for WifiMac {
    fn read(&mut self, off: u32) -> u32 { WifiMac::read(self, 0x33 + (off >> 12), off & 0xfff) }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { WifiMac::write(self, 0x33 + (off >> 12), off & 0xfff, v); WriteEffect::NONE }
    fn irq_sources(&self) -> u64 { self.irq() as u64 }
    fn debug(&mut self, on: bool) { self.log = on; }
    fn clock(&self) -> Option<ClockDomain> { Some(ClockDomain::Cpu) }
    fn tick(&mut self, ticks: u64) { self.now_cycles += ticks; self.pm_step(); }
    fn has_deadline(&self) -> bool { true }
    fn next_deadline(&self) -> Option<u64> { self.pm.next_us(&self.ram3, self.tsf()).map(|us| us.max(1) * (CPU_HZ / 1_000_000)) }
}
impl Device for LcdCam {
    fn read(&mut self, off: u32) -> u32 { LcdCam::read(self, off) }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { LcdCam::write(self, off, v); WriteEffect::NONE }
    fn irq_sources(&self) -> u64 { self.irq() as u64 }
    fn debug(&mut self, on: bool) { self.lcd_log = on; }
}
impl Device for Extmem {
    fn read(&mut self, off: u32) -> u32 { Extmem::read(self, off) }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { Extmem::write(self, off, v); WriteEffect::NONE }
}
impl Device for Wdev {
    fn read(&mut self, off: u32) -> u32 { Wdev::read(self, off) }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { Wdev::write(self, off, v); WriteEffect::NONE }
}
/// The FE (RF front end) block is otherwise unmodelled; the one bit the WiFi blob polls is the
/// "IQ estimation done" flag at +0x174, set once a virtual AP exists (`pre_access` keeps it current).
#[derive(emu_snap::Snap)]
pub struct FeIq { word: u32, pub done: bool }
impl Device for FeIq {
    fn read(&mut self, _off: u32) -> u32 { self.word | if self.done { 1 << 16 } else { 0 } }
    fn write(&mut self, _off: u32, v: u32) -> WriteEffect { self.word = v; WriteEffect::NONE }
}

// ------------------------------------------------------------------ USB OTG: the DWC2 core, its wrapper and the PHY switch
/// Offset at which the table mounts USB_WRAP (block 0x39) into `UsbOtg`, past the core's FIFO windows.
const USB_WRAP_AT: u32 = 0x4_0000;
/// One full-speed frame.
const USB_FRAME: u64 = CPU_HZ / 1000;
// USB_WRAP_OTG_CONF (IDF v5.5.5 components/soc/esp32s3/register/soc/usb_wrap_reg.h)
const WRAP_PHY_SEL: u32 = 1 << 2;
const WRAP_PAD_PULL_OVERRIDE: u32 = 1 << 12;
const WRAP_DP_PULLUP: u32 = 1 << 13;
const WRAP_PAD_ENABLE: u32 = 1 << 18;
/// Reset value: USB_PAD_ENABLE, AHB_CLK_FORCE_ON, PHY_CLK_FORCE_ON (usb_wrap_reg.h defaults).
const WRAP_CONF_RESET: u32 = WRAP_PAD_ENABLE | (1 << 19) | (1 << 20);
// GPIO matrix input signals of the OTG core (IDF soc/esp32s3/include/soc/gpio_sig_map.h)
const SIG_USB_OTG_IDDIG: usize = 58;
const SIG_USB_OTG_AVALID: usize = 59;
const SIG_USB_SRP_BVALID: usize = 60;

/// The OTG controller as the S3 has it: the DWC2 core (block 0x80 and its FIFO windows), the
/// USB_WRAP registers that connect it to a transceiver (block 0x39), and the computer on the other
/// end of the cable. The board's USB connector is the internal transceiver; the core reaches it
/// only while RTC_CNTL_USB_CONF routes that transceiver to the wrapper instead of to USB
/// Serial/JTAG (TRM v1.8 §32.3.1). Every millisecond the host gets a frame; the bus runs it
/// (`frames_due`), because with buffer DMA the core needs memory around the frame's transactions.
/// A board may put a USB device on the pins instead of the connector (`BoardModel::usb_device`):
/// then there is no computer, and the core in host mode drives that device.
#[derive(emu_snap::Snap)]
pub struct UsbOtg {
    pub core: esp_periph::Dwc2,
    pub host: esp_soc::usb_host::UsbHost,
    /// the device the board has on the USB pins, if any (its state is the board's)
    #[snap(skip)]
    pub device: Option<Box<dyn esp_periph::UsbPort + Send>>,
    wrap_conf: u32, wrap_test: u32, wrap_ram: RegRam,
    /// the internal transceiver is the core's
    pub on_phy: bool,
    acc: u64,
    /// frames whose time has come, for the bus to run
    pub frames_due: u32,
}
impl Default for UsbOtg { fn default() -> Self { Self::new() } }

/// The cable as the host sees it: the core behind the wrapper's pad and pull-up controls.
struct UsbCable<'a> { core: &'a mut esp_periph::Dwc2, pullup: bool }
impl esp_periph::UsbPort for UsbCable<'_> {
    fn attached(&self) -> bool { self.pullup }
    fn reset_begin(&mut self) { self.core.reset_begin() }
    fn reset_end(&mut self) { self.core.reset_end() }
    fn sof(&mut self, frame: u16) { self.core.sof(frame) }
    fn idle(&mut self) { self.core.idle() }
    fn setup(&mut self, addr: u8, p: [u8; 8]) -> esp_periph::Handshake { self.core.setup(addr, p) }
    fn out(&mut self, addr: u8, ep: u8, d: &[u8]) -> esp_periph::Handshake { self.core.out(addr, ep, d) }
    fn input(&mut self, addr: u8, ep: u8) -> Result<Vec<u8>, esp_periph::Handshake> { self.core.input(addr, ep) }
}

impl UsbOtg {
    pub fn new() -> Self { UsbOtg { core: esp_periph::Dwc2::new(), host: Default::default(), device: None, wrap_conf: WRAP_CONF_RESET, wrap_test: 0, wrap_ram: RegRam::new(), on_phy: false, acc: 0, frames_due: 0 } }
    /// D+ is pulled up on the connector: the transceiver is the core's, its pads are enabled, and
    /// the pull-up is either the core's own (device mode, session valid, not soft-disconnected)
    /// or forced by USB_WRAP_PAD_PULL_OVERRIDE.
    pub fn pullup(&self) -> bool {
        if !self.on_phy || self.wrap_conf & WRAP_PAD_ENABLE == 0 { return false; }
        if self.wrap_conf & WRAP_PAD_PULL_OVERRIDE != 0 { self.wrap_conf & WRAP_DP_PULLUP != 0 } else { self.core.pullup() }
    }
    /// The internal transceiver is selected by the wrapper (USB_WRAP_PHY_SEL clear).
    pub fn wants_internal_phy(&self) -> bool { self.wrap_conf & WRAP_PHY_SEL == 0 }
    /// The OTG session inputs as the GPIO matrix presents them (usb_phy.c routes constants there).
    pub fn set_session(&mut self, gpio: &Gpio) {
        let level = |sig: usize| {
            let sel = gpio.func_in_sel[sig];
            let v = match sel & 0x3f { 0x38 => true, 0x3c => false, pin => (gpio.input >> pin) & 1 != 0 };
            v ^ (sel & 0x40 != 0)
        };
        self.core.iddig = level(SIG_USB_OTG_IDDIG);
        self.core.avalid = level(SIG_USB_OTG_AVALID);
        self.core.bvalid = level(SIG_USB_SRP_BVALID);
    }
    /// SYSTEM_PERIP_RST_EN0.USB_RST (IDF usb_wrap_ll.h _usb_wrap_ll_reset_register): the core and
    /// the wrapper return to reset; the session inputs from the matrix and the cable stay.
    pub fn reset(&mut self) {
        let c = &self.core;
        let (iddig, avalid, bvalid, log) = (c.iddig, c.avalid, c.bvalid, c.log);
        self.core = esp_periph::Dwc2::new();
        let c = &mut self.core;
        (c.iddig, c.avalid, c.bvalid, c.log) = (iddig, avalid, bvalid, log);
        self.wrap_conf = WRAP_CONF_RESET; self.wrap_test = 0; self.wrap_ram = RegRam::new();
    }
    /// The core reaches the wires: the transceiver is its and the pads are enabled.
    pub fn wired(&self) -> bool { self.on_phy && self.wrap_conf & WRAP_PAD_ENABLE != 0 }
    /// One frame of the host's traffic (no computer is there when the board has a device on the pins).
    pub fn frame(&mut self) {
        if self.device.is_some() { return; }
        let pullup = self.pullup();
        if !pullup && !self.host.busy() { return; }
        self.host.frame(&mut UsbCable { core: &mut self.core, pullup });
    }
}
impl Device for UsbOtg {
    fn read(&mut self, off: u32) -> u32 {
        if off < USB_WRAP_AT { return self.core.read(off); }
        match off - USB_WRAP_AT { 0x0 => self.wrap_conf, 0x4 => self.wrap_test, 0x3fc => 0x0210_2010, o => self.wrap_ram.fallback_read(o) }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        if off < USB_WRAP_AT { self.core.write(off, v); return WriteEffect::NONE; }
        match off - USB_WRAP_AT { 0x0 => self.wrap_conf = v, 0x4 => self.wrap_test = v, o => self.wrap_ram.fallback_write(o, v) }
        WriteEffect::NONE
    }
    fn irq_sources(&self) -> u64 { self.core.irq() as u64 }
    fn clock(&self) -> Option<ClockDomain> { Some(ClockDomain::Cpu) }
    fn tick(&mut self, cycles: u64) {
        self.acc += cycles;
        while self.acc >= USB_FRAME { self.acc -= USB_FRAME; self.frames_due += 1; }
    }
    fn has_deadline(&self) -> bool { true }
    /// While anything is attached, device time must not run past the next frame.
    fn next_deadline(&self) -> Option<u64> { (self.pullup() || self.host.busy() || self.core.host_powered()).then(|| USB_FRAME - self.acc) }
    fn debug(&mut self, on: bool) { self.core.log = on; self.host.log = on; }
}

// ------------------------------------------------------------------ all together
#[derive(emu_snap::Snap)]
pub struct Peripherals {
    pub usb: UsbSerialJtag,
    pub usb_otg: UsbOtg,
    pub uart: [Uart; 3],
    pub systimer: Systimer,
    pub timg: [TimerGroup; 2],
    pub intmatrix: IntMatrix,
    pub gpio: Gpio,
    pub rtc: RtcCntl,
    pub efuse: Efuse,
    pub system: SystemRegs,
    pub extmem: Extmem,
    pub spi0: SpiMem,
    pub spi1: SpiMem,
    pub i2c: [crate::i2c::I2c; 2],
    pub lcd_cam: LcdCam,
    pub spi2: GpSpi,
    pub spi3: GpSpi,
    pub pcnt: Pcnt,
    /// RTC IO (at 0x400 of RTC's block, its pad registers in `rtc.ram`), and the chip's sleep
    pub rtc_io: RtcIo,
    pub sleep: Sleep,
    /// the signals between the peripherals and the pads (`esp_periph::fabric`)
    pub fabric: Fabric,
    pub sdmmc: esp_periph::Sdmmc,
    pub wifi: WifiMac,
    pub fe: FeIq,
    pub aes: Aes,
    pub rsa: Rsa,
    pub sha: Sha,
    pub wdev: Wdev,
    pub i2c_mst: esp_periph::regi2c::I2cMst,
    pub gdma: Gdma,
    pub i2s0: I2s,
    pub i2s1: I2s,
    /// their clocks on the pads: matrix output signals 22 (I2S0O_BCK) to 32 (I2S1I_WS)
    i2s_clocks: Clocks,
    pub rmt: Rmt,
    pub io_mux: RegRam,
    /// register RAM behind unmodelled blocks, first-touch logging, pc attribution
    pub misc: Misc,
    /// experiment hook: ESP_EMU_FAKE_READ=addr:or[:and],... applied to register reads
    pub fake_reads: HashMap<u32, (u32, u32)>,
    clock: ClockTree<4>,
    pub spi_exec: bool,       // SPI1 command pending execution against the flash array
    last_status: [u32; 4],
    pub intmatrix_dirty: bool,
    pub ledc: Ledc,
    pub mcpwm: [Mcpwm; 2],
    /// the BLE link controller (`esp_soc::ble::lc`), the same core as the C3's; it joins the
    /// device set when the firmware first touches its block
    pub ble_lc: esp_soc::ble::lc::BleLc<BleLayout>,
    /// UHCI0's receive side: what a UART it is attached to has received for its GDMA channel
    pub uhci_rx: UhciRx,
}

/// UHCI0 attached to a UART (`UHCI_CONF0_REG` UARTn_CE, soc/uhci_struct.h) takes the bytes the
/// UART receives into the GDMA IN channel of peripheral 2 (`SOC_GDMA_TRIG_PERIPH_UHCI0`,
/// soc/gdma_channel.h) instead of the RX FIFO, and with UART_IDLE_EOF_EN ends the packet (an
/// IN_SUC_EOF) once the line has been idle for UART_RX_IDLE_THRHD bit times (`UART_IDLE_CONF_REG`
/// at 0x48, reset value 256; soc/uart_reg.h). Nothing else of UHCI (separators, escapes, the
/// packet header, its own TX path) is modelled: the uart-uhci driver turns those off and sends
/// through the TX FIFO.
#[derive(Default, emu_snap::Snap)]
pub struct UhciRx {
    /// bytes received, not in memory yet
    pub data: Vec<u8>,
    /// the cycle the last byte was complete at
    pub last_cycle: u64,
    /// bytes went into the channel since its last EOF
    pub open: bool,
    /// the idle time that ends a packet, in CPU cycles at 240 MHz
    pub idle_cycles: u64,
}
pub const UHCI0_BLOCK: u32 = 0x14;
/// UHCI_CONF0_REG: UART0_CE bit 2 (UART1 3, UART2 4), UART_IDLE_EOF_EN bit 8.
pub const UHCI_CONF0_UART0_CE: u32 = 1 << 2;
pub const UHCI_CONF0_IDLE_EOF: u32 = 1 << 8;
/// The GDMA peripheral number of UHCI0.
pub const GDMA_PERI_UHCI0: u32 = 2;
/// SOC_GDMA_TRIG_PERIPH_RMT0 (soc/gdma_channel.h)
pub const GDMA_PERI_RMT: u32 = 9;

/// The S3's DRAM begins at SRAM offset 0x8000 (`bus.rs`), its device time counts at 240 MHz.
#[derive(emu_snap::Snap)]
pub struct BleLayout;
impl esp_soc::ble::lc::Layout for BleLayout {
    const CPU_HZ: u64 = CPU_HZ;
    const DRAM_LOW: u32 = crate::bus::DRAM_LOW;
    const DRAM_IN_SRAM: usize = 0x8000;
}

// Every peripheral, where it sits, and its interrupt source numbers. Entries for one block are
// tried in order: a range-limited entry goes before the full-block one behind it.
device_set! { Peripherals; clock: (clock) CPU_HZ, [(ClockDomain::Systimer, 15), (ClockDomain::Apb, 3), (ClockDomain::RtcSlow, 1600), (ClockDomain::Cpu, 1)];
    0x31 "BLE_LC" optional (ble_lc) => [SRC_RWBLE];
    0x42 "BLE_LC" alias (ble_lc) delta 0x1000 => [];
    0x00 "UART0" (uart[0]) => [SRC_UART0];
    0x10 "UART1" (uart[1]) => [SRC_UART1];
    0x2e "UART2" (uart[2]) => [SRC_UART2];
    0x38 "USB_SERIAL_JTAG" (usb) => [SRC_USB_SERIAL_JTAG];
    0x80 "USB_OTG" (usb_otg) => [SRC_USB];
    // the 16 push/pop windows of the core's FIFOs (TRM v1.8 §32.3.2.2) and the wrapper
    0x81 "USB_OTG" alias (usb_otg) delta 0x1000 => [];
    0x82 "USB_OTG" alias (usb_otg) delta 0x2000 => [];
    0x83 "USB_OTG" alias (usb_otg) delta 0x3000 => [];
    0x84 "USB_OTG" alias (usb_otg) delta 0x4000 => [];
    0x85 "USB_OTG" alias (usb_otg) delta 0x5000 => [];
    0x86 "USB_OTG" alias (usb_otg) delta 0x6000 => [];
    0x87 "USB_OTG" alias (usb_otg) delta 0x7000 => [];
    0x88 "USB_OTG" alias (usb_otg) delta 0x8000 => [];
    0x89 "USB_OTG" alias (usb_otg) delta 0x9000 => [];
    0x8a "USB_OTG" alias (usb_otg) delta 0xa000 => [];
    0x8b "USB_OTG" alias (usb_otg) delta 0xb000 => [];
    0x8c "USB_OTG" alias (usb_otg) delta 0xc000 => [];
    0x8d "USB_OTG" alias (usb_otg) delta 0xd000 => [];
    0x8e "USB_OTG" alias (usb_otg) delta 0xe000 => [];
    0x8f "USB_OTG" alias (usb_otg) delta 0xf000 => [];
    0x90 "USB_OTG" alias (usb_otg) delta 0x10000 => [];
    0x39 "USB_WRAP" alias (usb_otg) delta 0x40000 => [];
    0x23 "SYSTIMER" (systimer) => [SRC_SYSTIMER_T0, SRC_SYSTIMER_T1, SRC_SYSTIMER_T2];
    0x1f "TIMG0" (timg[0]) => [SRC_TG0_T0, SRC_TG0_T1, SRC_TG0_WDT];
    0x20 "TIMG1" (timg[1]) => [SRC_TG1_T0, SRC_TG1_T1, SRC_TG1_WDT];
    0x19 "LEDC" optional (ledc) => [SRC_LEDC];
    0x1e "MCPWM0" optional (mcpwm[0]) => [SRC_PWM0];
    0x2c "MCPWM1" optional (mcpwm[1]) => [SRC_PWM1];
    0xc2 "INTERRUPT" (intmatrix) => [];
    0x04 "GPIO" (gpio) => [SRC_GPIO];
    0x08 "RTC" (rtc) => [];
    0x07 "EFUSE" (efuse) => [];
    0xc0 "SYSTEM" (system) => [SRC_FROM_CPU0, SRC_FROM_CPU0 + 1, SRC_FROM_CPU0 + 2, SRC_FROM_CPU0 + 3];
    0xc4 "EXTMEM" (extmem) => [];
    0x09 "IO_MUX" (io_mux) => [];
    0x02 "SPI1" (spi1) => [];
    0x03 "SPI0" (spi0) => [];
    0x3b "SHA" (sha) => [];
    0x0e "I2C_MST" (i2c_mst) => [];
    0x3f "GDMA" (gdma) => [SRC_DMA_OUT_CH0, SRC_DMA_OUT_CH0 + 1, SRC_DMA_OUT_CH0 + 2, SRC_DMA_OUT_CH0 + 3, SRC_DMA_OUT_CH0 + 4,
                           SRC_DMA_IN_CH0, SRC_DMA_IN_CH0 + 1, SRC_DMA_IN_CH0 + 2, SRC_DMA_IN_CH0 + 3, SRC_DMA_IN_CH0 + 4];
    0x0f "I2S0" (i2s0) => [SRC_I2S0];
    0x2d "I2S1" (i2s1) => [SRC_I2S1];
    0x16 "RMT" (rmt) => [SRC_RMT];
    0x13 "I2C0" (i2c[0]) => [SRC_I2C0];
    0x27 "I2C1" (i2c[1]) => [SRC_I2C1];
    0x41 "LCD_CAM" (lcd_cam) => [SRC_LCD_CAM];
    0x24 "SPI2" (spi2) => [SRC_SPI2];
    0x25 "SPI3" (spi3) => [SRC_SPI3];
    0x17 "PCNT" (pcnt) => [SRC_PCNT];
    0x28 "SDMMC" (sdmmc) => [SRC_SDIO_HOST];
    0x33 "WIFI_MAC" (wifi) => [SRC_WIFI_MAC];
    0x34 "WIFI_MAC" alias (wifi) delta 0x1000 => [];
    // block 0x35 is the MAC's third block for its timers (µs counter, TSF, TBTT, timers, their interrupts) and WDEV otherwise
    0x35 "WIFI_MAC" alias (wifi) delta 0x2000 @ 0x00..=0x7b => [];
    0x35 "WIFI_MAC" alias (wifi) delta 0x2000 @ 0x110..=0x11f => [];
    0x35 "WIFI_MAC" alias (wifi) delta 0x2000 @ 0x128..=0x12b => [];
    0x35 "WDEV" (wdev) => [];
    0x3a "AES" (aes) => [SRC_AES];
    0x3c "RSA" (rsa) => [SRC_RSA];
    0x06 "FE" (fe) @ 0x174..=0x177 => [];
}

impl DeviceSet for Peripherals {
    const BASE: u32 = PERIPH_BASE;
    fn regspec() -> &'static [esp_periph::regcheck::RegSpec] { esp_periph::regspec!("regspec.txt") }
    fn block_name(block: u32) -> &'static str { Peripherals::block_name(block) }
    fn misc(&self) -> &Misc { &self.misc }
    fn misc_mut(&mut self) -> &mut Misc { &mut self.misc }
    /// The three registers whose value depends on another device.
    fn pre_access(&mut self, block: u32, off: u32, write: bool) {
        match block {
            0xc2 if !write => self.intmatrix.status = self.source_status(),   // INTERRUPT_*_STATUS reads the live sources
            0x35 => self.wifi.now_cycles = self.clock.cycles(),               // TSF timestamps
            0x04 if !write && matches!(off, 0x3c | 0x40) => self.show_signals(),
            0x08 => {
                self.rtc.now_cycles = self.clock.cycles();                    // SENS ADC samples analog sources at this time
                if !write && off == 0x424 { self.show_signals(); }
                if off >= 0x800 { self.show_signals(); let (high, mid, _) = self.gpio.analog_levels(); self.rtc.analog.pads = (high, mid); }
            }
            0x06 => self.fe.done = self.wifi.air.has_ap(),                    // IQ estimation completes once there is an AP
            // The link controller costs nothing until the firmware starts Bluetooth. Its power,
            // clock and reset gating (SYSCON WIFI_CLK_EN / WIFI_RST_EN on the C3) is taken as
            // open on the S3 (**guess**: the controller enables them before it touches the core).
            0x31 if !self.ble_lc.enabled() => { self.ble_lc.enable_at(self.clock.cycles()); self.ble_lc.accessible = true; mmio::Dispatch::refresh_optional(self, 0x31); }
            0x42 => self.ble_lc.lp_hz = esp_soc::ble::lc::lp_clock_hz(self.system.ram.read(0x28), self.system.ram.read(0x2c)),   // the clock a sleep is counted in
            _ => {}
        }
    }
}

impl Peripherals {
    pub fn new(mac: [u8; 6]) -> Self {
        Peripherals {
            usb: UsbSerialJtag::new(CPU_HZ), usb_otg: UsbOtg::new(), uart: [Uart::new(UartLayout::S3), Uart::new(UartLayout::S3), Uart::new(UartLayout::S3)], systimer: Systimer::new(),
            timg: [TimerGroup::new(), TimerGroup::new()], intmatrix: IntMatrix::new(), gpio: Gpio::new(), ledc: Ledc::new(LedcLayout::S3), mcpwm: [Mcpwm::new(160, 9), Mcpwm::new(166, 9)], ble_lc: Default::default(), uhci_rx: UhciRx::default(), rtc: RtcCntl::new(),
            efuse: Efuse::new(mac), system: {
                // every peripheral clocked (SystemRegs::new: PERIP_CLK_EN0/1 all ones) and so out of
                // reset too (PERIP_RST_EN0/1 0), not at the SVD's reset values (RST_EN1 0x1fe holds
                // LCD_CAM in reset): drivers that release a reset only when they find the clock off
                // (esp32-camera's ll_cam) would leave it held
                let mut s = SystemRegs::new(0x30);
                s.ram.write(0x20, 0); s.ram.write(0x24, 0);
                s
            }, extmem: Extmem::new(), spi0: Self::new_spi0(), spi1: SpiMem::new(true),
            i2c: [crate::i2c::I2c::new().with_bus_time(40_000_000), crate::i2c::I2c::new().with_bus_time(40_000_000)], lcd_cam: LcdCam::new(), spi2: GpSpi::new(), spi3: GpSpi::new(), pcnt: Pcnt::new(4, 3), rtc_io: RtcIo::new(&rtc_io::S3), sleep: Sleep::default(), fabric: Fabric::new(CPU_HZ, (SIG_IN_FUNC208, 5)), sdmmc: esp_periph::Sdmmc::new(), wifi: WifiMac::new(), fe: FeIq { word: 0, done: false },
            aes: Aes::new(), rsa: Rsa::new(), sha: Sha::new(), wdev: Wdev::new(), i2c_mst: Default::default(), gdma: Gdma::new(), i2s0: I2s::new(CPU_HZ), i2s1: I2s::new(CPU_HZ), i2s_clocks: Clocks::new(11, CPU_HZ), rmt: Rmt::new(CPU_HZ),
            io_mux: RegRam::new(), misc: Misc::new(), fake_reads: std::env::var("ESP_EMU_FAKE_READ").ok().map(|v| v.split(',').filter_map(|e| { let mut p = e.split(':'); let a = u32::from_str_radix(p.next()?.trim_start_matches("0x"), 16).ok()?; let o = u32::from_str_radix(p.next().unwrap_or("0").trim_start_matches("0x"), 16).ok()?; let m = u32::from_str_radix(p.next().unwrap_or("ffffffff").trim_start_matches("0x"), 16).ok()?; Some((a, (o, m))) }).collect()).unwrap_or_default(),
            clock: Self::new_clock(),
            spi_exec: false, last_status: [0; 4], intmatrix_dirty: false,
        }
    }

    /// SPI0, the cache's side of the MSPI controller, with the reset values of the registers the
    /// cache timing reads (`soc/esp32s3/register/soc/spi_mem_reg.h`): CTRL (fast read, WP, D/Q
    /// polarity), CLOCK and SRAM_CLK (core clock / 4), USER (command phase), USER1 (24-bit
    /// address, 8 dummy clocks), USER2 (8-bit command), CACHE_SCTRL (PSRAM command, 24-bit
    /// address, 2 dummy clocks).
    fn new_spi0() -> SpiMem {
        let mut s = SpiMem::new(false);
        for (off, v) in [(0x08, 0x002c_a000), (0x14, 0x0003_0103), (0x18, 1 << 31), (0x1c, 0x5c00_0007), (0x20, 0x7000_0000), (0x40, 0x0055_c070), (0x50, 0x0003_0103)] { s.regs.write(off, v); }
        s
    }

    pub fn block_name_pub(block: u32) -> String { Self::block_name(block).to_string() }
    fn block_name(block: u32) -> &'static str {
        match block {
            0x00 => "UART0", 0x02 => "SPI1", 0x03 => "SPI0", 0x04 => "GPIO", 0x05 => "FE2", 0x06 => "FE", 0x07 => "EFUSE", 0x08 => "RTC", 0x09 => "IO_MUX",
            0x0b => "HINF", 0x0c => "UHCI1", 0x0f => "I2S0", 0x10 => "UART1", 0x11 => "BT", 0x13 => "I2C0", 0x14 => "UHCI0", 0x15 => "SLCHOST", 0x16 => "RMT", 0x17 => "PCNT",
            0x18 => "SLC", 0x19 => "LEDC", 0x1c => "NRX", 0x1d => "BB", 0x1e => "PWM0", 0x1f => "TIMG0", 0x20 => "TIMG1", 0x21 => "RTC_SLOWMEM", 0x23 => "SYSTIMER",
            0x24 => "SPI2", 0x25 => "SPI3", 0x26 => "APB_CTRL", 0x27 => "I2C1", 0x28 => "SDMMC", 0x2a => "PERI_BACKUP", 0x2b => "TWAI", 0x2c => "PWM1", 0x2d => "I2S1", 0x2e => "UART2", 0x33 => "WIFI_MAC", 0x34 => "WIFI_MAC2", 0x35 => "WDEV", 0x0e => "I2C_MST",
            0x38 => "USB_SERIAL_JTAG", 0x39 => "USB_WRAP", 0x80..=0x90 => "USB_OTG", 0x3a => "AES", 0x3b => "SHA", 0x3c => "RSA", 0x3d => "DS", 0x3e => "HMAC", 0x3f => "GDMA", 0x40 => "APB_SARADC", 0x41 => "LCD_CAM",
            0xc0 => "SYSTEM", 0xc1 => "SENSITIVE", 0xc2 => "INTERRUPT", 0xc4 => "EXTMEM", 0xc5 => "MMU", 0xce => "ASSIST_DEBUG", 0xcf => "ASSIST_DEBUG2", 0xd0 => "WCL",
            _ => "?",
        }
    }

    pub fn uart_route(&self, port: usize) -> esp_soc::uart::UartRoute {
        // ESP-IDF v5.5.4 components/soc/esp32s3/include/soc/clk_tree_defs.h:
        // UART_SCLK_RTC = SOC_MOD_CLK_RC_FAST, SOC_CLK_RC_FAST_FREQ_APPROX = 17.5 MHz.
        // IDF 4.4 used 20 MHz (RTC_CLK_FREQ).
        let clock = self.uart[port].clock_config();
        esp_soc::uart::UartPins::S3.route(port, &self.gpio, &self.io_mux,
            self.uart[port].baud(clock, 17_500_000))
    }

    pub fn uart_pin_input(&mut self, input: &esp_soc::uart::UartInput) {
        let routes: [_; 3] = std::array::from_fn(|port| self.uart_route(port));
        // a UART that UHCI0 is attached to hands what it receives to UHCI's GDMA channel
        let conf0 = self.misc.generic.get(&UHCI0_BLOCK).map_or(0, |r| r.read(0));
        if let Some(port) = (0..3).find(|&p| routes[p].rx_pin == Some(input.pin) && conf0 & (UHCI_CONF0_UART0_CE << p) != 0) {
            if self.gdma.in_channel_for(GDMA_PERI_UHCI0).is_some() && !input.data.is_empty() {
                if !routes[port].matches_baud(input.baud) { self.uart[port].int_raw |= esp_periph::uart::INT_FRM_ERR; return; }
                let bits = match self.uart[port].reg(0x48) & 0x3ff { 0 => 256, n => n } as u64;
                self.uhci_rx.idle_cycles = if conf0 & UHCI_CONF0_IDLE_EOF != 0 { bits * CPU_HZ / input.baud.max(1) as u64 } else { u64::MAX };
                self.uhci_rx.data.extend_from_slice(&input.data);
                return;
            }
        }
        esp_soc::uart::uart_pin_input(&mut self.uart, input, &routes);
    }

    pub fn read32(&mut self, addr: u32) -> u32 {
        // SDHOST CDETECT: the card detect inputs SDHOST_CARD_DETECT_N_1/2 (194/195,
        // `gpio_sig_map.h`) as the GPIO matrix routes them; ESP-IDF ties them to the constant
        // zero input when the board has no detect switch (`sdmmc_host_init_slot`)
        if addr == 0x6002_8050 { for s in 0..2 { self.sdmmc.card_detect_n[s] = self.gpio.signal_in(194 + s, 0x38, 0x3c); } }
        // SDHOST WRTPRT: SDHOST_CARD_WRITE_PRT_1/2 (196/197)
        if addr == 0x6002_8054 { for s in 0..2 { self.sdmmc.write_protect[s] = self.gpio.signal_in(196 + s, 0x38, 0x3c).unwrap_or(false); } }
        let mut v = mmio::read32(self, addr);
        match addr {
            0x6000_8424 => v = self.rtc_io.levels(&self.gpio) << 10,                      // RTC_GPIO_IN
            0x6000_8400..=0x6000_8420 => v = self.rtc_io.read_own(addr - 0x6000_8400),
            0x6000_80e4 | 0x6000_8128 | 0x6000_8130 => v = self.rtc.ram.read(addr & 0xfff),   // written by the sleep model
            _ => {}
        }
        if !self.fake_reads.is_empty() { if let Some(&(o, m)) = self.fake_reads.get(&addr) { v = (v & m) | o; } }
        v
    }

    pub fn write32(&mut self, addr: u32, v: u32) {
        // SDHOST CMD with START_CMD (bit 31): the cards on board pins answer in the slot whose
        // CCLK and CCMD the GPIO matrix routes to them — SDHOST_CCLK_OUT_1/2 = 172/173,
        // SDHOST_CCMD_OUT_1/2 = 178/179 (`soc/esp32s3/include/soc/gpio_sig_map.h`); the S3 has
        // no IO MUX function for the SD host (SOC_SDMMC_USE_GPIO_MATRIX)
        if addr == 0x6002_802c && v & (1 << 31) != 0 {
            let out = self.gpio.func_out_sel;
            let sig = |pin: u8| out.get(pin as usize).map(|s| s & 0x1ff);
            self.sdmmc.route(|p| (0..2).find(|&s| sig(p.clk) == Some(172 + s as u32) && sig(p.cmd) == Some(178 + s as u32)));
        }
        // IDF v5.5.4 components/soc/esp32s3/register/soc/io_mux_reg.h:42-50 (FUN_PD/PU).
        if (0x60009004..=0x600090c4).contains(&addr) {
            let pin = ((addr - 0x60009004) / 4) as u8;
            self.gpio.set_pad(pin, v);
            self.gpio.set_input_enable(pin, v & (1 << 9) != 0);              // FUN_IE
        }
        if matches!(addr, 0x6001_3004 | 0x6002_7004) && v & (1 << 5) != 0 {
            let bus = usize::from(addr == 0x6002_7004);
            if self.i2c[bus].has_pinned_devices() {
                let sda = if bus == 0 { 90 } else { 92 };
                let pins = self.i2c_pin(sda).zip(self.i2c_pin(sda - 1));
                self.i2c[bus].set_pins(pins);
            }
        }
        if addr == PERIPH_BASE + 0xc0020 && v & (1 << 11) != 0 { self.ledc = Ledc::new(LedcLayout::S3); }
        // IDF v5.5.5 soc/esp32s3/register/soc/system_reg.h: PERIP_RST_EN0.USB_RST bit 23
        if addr == PERIPH_BASE + 0xc0020 && v & (1 << 23) != 0 { self.usb_otg.reset(); }
        if addr == PERIPH_BASE + 0xc0020 {
            for (group, bit) in [17, 20].iter().enumerate() { if v & (1 << bit) != 0 { self.mcpwm[group] = Mcpwm::new(160 + group as u32 * 6, 9); } }
        }
        let fx = mmio::write32(self, addr, v);
        if addr == PERIPH_BASE + 0x8120 || addr == PERIPH_BASE + 0xc0020 || (PERIPH_BASE + 0x39000..PERIPH_BASE + 0x3a000).contains(&addr) { self.route_usb_phy(); }
        if (PERIPH_BASE + 0x4154 + 4 * SIG_USB_OTG_IDDIG as u32..=PERIPH_BASE + 0x4154 + 4 * SIG_USB_SRP_BVALID as u32).contains(&addr) { self.usb_otg.set_session(&self.gpio); }
        if fx.contains(WriteEffect::SPI_EXEC) { self.spi_exec = true; }
        if fx.contains(WriteEffect::INTMAP) { self.intmatrix_dirty = true; }
        // ESP-IDF v5.5.4 soc/system_reg.h: PERIP_CLK_EN1/RST_EN1 LCD_CAM bit 8.
        if addr == PERIPH_BASE + 0xc001c || addr == PERIPH_BASE + 0xc0024 {
            self.lcd_cam.set_clock_enabled(self.system.read(0x1c) & (1 << 8) != 0 && self.system.read(0x24) & (1 << 8) == 0);
        }
        if addr == PERIPH_BASE + 0xc0018 || addr == PERIPH_BASE + 0xc0020 {
            for (group, bit) in [17, 20].iter().enumerate() { self.mcpwm[group].clock_enabled = self.system.read(0x18) & (1 << bit) != 0 && self.system.read(0x20) & (1 << bit) == 0; }
            self.ledc.clock_enabled = self.system.read(0x18) & (1 << 11) != 0 && self.system.read(0x20) & (1 << 11) == 0;
            for block in [0x19, 0x1e, 0x2c] { self.refresh_optional(block); }
        }
        // PERIP_RST_EN0.RMT_RST bit 9, PCNT_RST bit 10
        if addr == PERIPH_BASE + 0xc0020 && v & (1 << 9) != 0 { self.rmt = Rmt::new(CPU_HZ); }
        if addr == PERIPH_BASE + 0xc0020 && v & (1 << 10) != 0 { self.pcnt = Pcnt::new(4, 3); }
        if addr.wrapping_sub(PERIPH_BASE) < PERIPH_END - PERIPH_BASE { self.signals_written((addr - PERIPH_BASE) >> 12, addr & 0xfff, v); }
    }

    /// Connect the internal USB transceiver — the board's USB connector — to USB Serial/JTAG or to
    /// the OTG wrapper (TRM v1.8 §32.3.1; IDF v5.5.5 hal/esp32s3/include/hal/usb_wrap_ll.h
    /// usb_wrap_ll_phy_enable_external): RTC_CNTL_USB_CONF.SW_HW_USB_PHY_SEL hands the choice to
    /// SW_USB_PHY_SEL (1: OTG), otherwise eFuse USB_PHY_SEL decides, taken here as not burnt (USB
    /// Serial/JTAG). The controller left without the transceiver sees no host.
    pub fn route_usb_phy(&mut self) {
        let conf = self.rtc.ram.read(0x120);
        let to_otg = conf & (1 << 20) != 0 && conf & (1 << 19) != 0;
        self.usb_otg.on_phy = to_otg && self.usb_otg.wants_internal_phy();
        self.usb.connected = !to_otg;
    }

    /// Whether SPI1 samples the flash and the PSRAM outside their data eyes (`mspi_eye`), with the
    /// delays both controllers take from SPI0's registers: DIN_MODE and DIN_NUM (0xac, 0xb0) for the
    /// flash, SPI_SMEM_DIN_MODE and _NUM (0xc0, 0xc4) for the PSRAM. Only the clocks with a known
    /// eye: SPI_MEM_CORE_CLK_SEL (0xec) 2 is 160 MHz, 3 is 240, and SPI1's CLOCK halves it.
    pub fn sampling_missed(&self) -> [bool; 2] {
        use esp_periph::mspi_eye::{S3_FLASH_120M_STR, S3_PSRAM_80M_DTR};
        let (spi0, spi1) = (&self.spi0.regs, &self.spi1.regs);
        if spi1.read(0x14) != 0x0001_0001 { return [false; 2]; }
        let delay = |mode, num| ((spi0.read(mode) & 7) as u8, (spi0.read(num) & 3) as u8);
        match spi0.read(0xec) & 3 {
            // the driver's 80 MHz test takes the extra dummy off the eye: its pattern repeats
            2 if self.spi1.psram_mode != esp_periph::PsramMode::Quad => { let (m, n) = delay(0xc0, 0xc4); [false, S3_PSRAM_80M_DTR.misses(m, n, 0)] }
            3 if self.spi1.flash_cr2 == 0 => { let (m, n) = delay(0xac, 0xb0); [S3_FLASH_120M_STR.misses(m, n, self.spi1.flash_extra_dummy()), false] }
            _ => [false; 2],
        }
    }

    /// Returns the number of words applied.
    pub fn init_regs(&mut self, addr: u32, v: u32) -> bool {
        if !(PERIPH_BASE..PERIPH_END).contains(&addr) { return false; }
        let block = (addr - PERIPH_BASE) >> 12; let off = addr & 0xfff;
        match block {
            0x08 => self.rtc.ram.write(off, v),
            0xc0 => { if (0x30..=0x3c).contains(&off) { return false; } self.system.ram.write(off, v) }
            0xc4 => self.extmem.ram.write(off, v),
            0x09 => self.io_mux.write(off, v),
            0x02 => { if off == 0 || (0x58..=0x94).contains(&off) { return false; } self.spi1.regs.write(off, v) }
            0x03 => { if off == 0 { return false; } self.spi0.regs.write(off, v) }
            0x0e => { Device::write(&mut self.i2c_mst, off, v); },
            0x26 | 0xc1 => self.misc.generic.entry(block).or_default().write(off, v),
            _ => return false,
        }
        true
    }

    /// Advance device time by `cycles` CPU cycles (every clocked device gets its own clock's
    /// ticks), then route GPIO input edges to the pulse counters.
    pub fn tick(&mut self, cycles: u64) -> bool {
        if self.sleep.asleep { return self.tick_asleep(cycles); }
        let mut irq_changed = Dispatch::tick(self, cycles);
        // a timer group's watchdog that reset the chip: the reset the SoC takes next
        for g in 0..2 {
            if let Some(system) = self.timg[g].wdt_reset.take() {
                if !self.rtc.sw_reset { self.rtc.sw_reset = true; self.rtc.reset_cause = esp_periph::mwdt::reset_cause(g, system); }
            }
        }
        self.i2s_clocks.tick(cycles);
        if self.fabric.watched() || !self.gpio.input_changes.is_empty() {
            let irqs = |p: &Self| (p.pcnt.irq(), p.gpio.irq(), p.mcpwm[0].irq_sources() | p.mcpwm[1].irq_sources(), p.rmt.irq());
            let before = irqs(self);
            self.settle_signals();
            irq_changed |= before != irqs(self);
        }
        irq_changed
    }

    /// A register write that may change where the signals go, or a level.
    #[inline]
    fn signals_written(&mut self, block: u32, off: u32, v: u32) {
        match block {
            // the pads' interrupts, the matrix; what counts or is captured
            0x04 if (0x74..0x620).contains(&off) => self.fabric.dirty = true,
            0x16 if off < 0x800 => self.fabric.dirty = true,
            0x17 | 0x1e | 0x2c => self.fabric.dirty = true,
            0x00 | 0x10 | 0x2e if off == 0x20 => self.fabric.dirty = true,
            0xc0 if off == 0x20 => self.fabric.dirty = true,
            0x08 => { if !self.rtc_written(off, v) { return; } }
            0x0f | 0x2d => self.i2s_clocked(),
            0x04 | 0x09 | 0x19 => {}
            _ => return,
        }
        self.settle_signals();
    }
    /// The clocks the I2S units put out now. MCLK (signals 21 and 23) is not modelled.
    fn i2s_clocked(&mut self) {
        for (unit, tx, bck, ws) in [(&self.i2s0, true, 22, 24), (&self.i2s0, false, 26, 27), (&self.i2s1, true, 28, 29), (&self.i2s1, false, 31, 32)] {
            let hz = unit.side(tx).clocks_hz(if tx { unit.tx_running() } else { unit.rx_running() });
            self.i2s_clocks.set_hz(bck - 22, hz.0);
            self.i2s_clocks.set_hz(ws - 22, hz.1);
        }
    }
    /// RTC_CNTL and RTC IO registers that act on the pads or put the chip to sleep; true when a pad
    /// may have changed.
    fn rtc_written(&mut self, off: u32, v: u32) -> bool {
        match off {
            0x400..=0x424 => { self.rtc_io.write(off - 0x400, v); }
            0x428..=0x4dc => {}
            // DIG_ISO, PAD_HOLD, DIG_PAD_HOLD
            0x94 | 0xd8 | 0xdc => { self.apply_holds(); return true; }
            0x4c => { let raw = self.rtc.ram.read(0x44) & !v; self.rtc.ram.write(0x44, raw); return false; }     // INT_CLR
            0xe0 if v & 1 << 22 != 0 => { self.rtc.ram.write(0xe0, v & !(1 << 22)); self.rtc.ram.write(0xe4, 0); return false; }   // EXT_WAKEUP1 STATUS_CLR
            0x18 if v & 1 << 31 != 0 => {                                     // STATE0 SLEEP_EN
                self.rtc.ram.write(0x18, v & !(1 << 31));
                // digital pads hold by themselves through deep sleep (DG_PAD_AUTOHOLD_EN)
                if self.rtc.ram.read(0x90) & 1 << 31 != 0 && self.rtc.ram.read(0x94) & 1 << 11 != 0 { let v = self.rtc.ram.read(0x94); self.rtc.ram.write(0x94, v | 1 << 9); self.apply_holds(); }
                let pads = self.rtc_io.levels(&self.gpio);
                let raised = self.sleep.enter(&sleep::S3, &mut self.rtc.ram, self.rtc.slow_ticks, pads, &self.gpio);
                let raw = self.rtc.ram.read(0x44);
                self.rtc.ram.write(0x44, raw | raised);
                return false;
            }
            _ => return false,
        }
        self.rtc_io.apply(&self.rtc.ram, 0x400, &mut self.gpio);
        true
    }
    /// The pads held now: RTC pads by RTC_CNTL_PAD_HOLD (a bit a pad), digital ones by
    /// DIG_PAD_HOLD (GPIO 21 at bit 0), FORCE_HOLD or the automatic hold of a deep sleep
    /// (DIG_ISO bits 15 and 9, unless FORCE_UNHOLD, 14, is set).
    pub(crate) fn apply_holds(&mut self) {
        let ram = &self.rtc.ram;
        let mut pads = u64::from(ram.read(0xd8) & 0x3f_ffff);
        let iso = ram.read(0x94);
        let all = iso & 1 << 14 == 0 && (iso & 1 << 15 != 0 || (iso & 1 << 9 != 0 && iso & 1 << 11 != 0));
        pads |= if all { u64::MAX << 21 } else { u64::from(ram.read(0xdc)) << 21 };
        self.gpio.set_held_pads(pads);
    }
    /// Time passes with the chip asleep: only the RTC domain counts, and a wake-up source may end
    /// it. Returns whether an interrupt line may have changed.
    fn tick_asleep(&mut self, cycles: u64) -> bool {
        let rtc = &mut self.rtc;
        self.clock.advance(&Self::CLOCKS, cycles, |d, t| if d == ClockDomain::RtcSlow { rtc.slow_ticks += t; });
        let pads = self.rtc_io.levels(&self.gpio);
        match self.sleep.check(&sleep::S3, &mut self.rtc.ram, self.rtc.slow_ticks, pads, &self.gpio) {
            Some(Woke::Light) => { let raw = self.rtc.ram.read(0x44); self.rtc.ram.write(0x44, raw | sleep::INT_WAKEUP); true }
            Some(Woke::Deep) => { self.rtc.sw_reset = true; self.rtc.reset_cause = 5; true }       // DEEPSLEEP
            None => false,
        }
    }
    /// Let the signals between the peripherals and the pads follow what happened up to now
    /// (`esp_periph::fabric`).
    #[inline]
    fn settle_signals(&mut self) {
        if self.fabric.watched() { self.settle_fabric(); } else { self.gpio.input_changes.clear(); }
    }
    /// The pads as a read finds them: signals nobody follows are only brought up to date here.
    #[inline]
    fn show_signals(&mut self) { if self.fabric.active() && !self.fabric.watched() { self.settle_fabric(); } }
    #[inline(never)]
    fn settle_fabric(&mut self) {
        let Peripherals { fabric, gpio, ledc, i2s_clocks, mcpwm: [pwm0, pwm1], pcnt, rmt, uart: [uart0, uart1, uart2], clock, .. } = self;
        // (soc/esp32s3/include/soc/gpio_sig_map.h)
        fabric.settle(gpio, &mut [
            Part { outputs: (73, 8), inputs: &[], device: ledc },
            Part { outputs: (81, 4), inputs: &[(81, 4, 0)], device: rmt },
            Part { outputs: (160, 6), inputs: &[(160, 9, 0)], device: pwm0 },
            Part { outputs: (166, 6), inputs: &[(169, 9, 0)], device: pwm1 },
            Part { outputs: (22, 11), inputs: &[], device: i2s_clocks },
            Part { outputs: (0, 0), inputs: &[(33, 16, 0)], device: pcnt },
            Part { outputs: (0, 0), inputs: &[(12, 1, 0)], device: uart0 },
            Part { outputs: (0, 0), inputs: &[(15, 1, 0)], device: uart1 },
            Part { outputs: (0, 0), inputs: &[(18, 1, 0)], device: uart2 },
        ], clock.cycles());
        for block in [0x1e, 0x2c] { self.refresh_optional(block); }
    }

    /// Raw per-source interrupt status (4 × 32 bits).
    pub fn source_status(&self) -> [u32; 4] { Dispatch::source_status(self) }

    /// The I2S controller carrying the board's audio output (whichever has played samples).

    /// Cycles until the next systimer or timer-group alarm can fire — the only device events
    /// firmware times precisely. Slightly conservative (one device tick early), never late.
    pub fn cycles_until_timer(&self) -> u32 {
        if self.sleep.asleep { return self.sleep.ticks_until(&sleep::S3, &self.rtc.ram, self.rtc.slow_ticks).map_or(u32::MAX, |t| (t.saturating_sub(1) * 1600).min(u32::MAX as u64) as u32); }
        let clocks = self.i2s_clocks.until_ps().map_or(u32::MAX, |ps| (ps as u128 * CPU_HZ as u128 / 1_000_000_000_000).clamp(1, u32::MAX as u128) as u32);
        Dispatch::cycles_until_deadline(self).min(clocks)
    }
    pub fn lines_dirty(&mut self) -> bool { let st = self.source_status(); if st != self.last_status { self.last_status = st; true } else { false } }
    /// Interrupt lines for both cores in one pass over the sources that are active.
    pub fn cpu_lines_both(&self) -> (u32, u32) {
        let st = self.last_status;
        let (mut l0, mut l1) = (0u32, 0u32);
        for (w, &word) in st.iter().enumerate() {
            let mut bits = word;
            while bits != 0 {
                let b = bits.trailing_zeros(); bits &= bits - 1;
                let src = w * 32 + b as usize; if src >= NUM_SOURCES { break; }
                let n0 = self.intmatrix.map[0][src]; if n0 < 32 { l0 |= 1 << n0; }
                let n1 = self.intmatrix.map[1][src]; if n1 < 32 { l1 |= 1 << n1; }
            }
        }
        (l0, l1)
    }

    /// CPU interrupt lines for `core` (bit n = Xtensa interrupt n) after the interrupt matrix.
    pub fn cpu_lines(&self, core: usize) -> u32 {
        let st = self.source_status();
        let mut lines = 0u32;
        for src in 0..NUM_SOURCES {
            if st[src / 32] & (1 << (src % 32)) != 0 { let n = self.intmatrix.map[core][src]; if n < 32 { lines |= 1 << n; } }
        }
        lines
    }
    /// SYSTEM_CORE_1_CONTROL_0: (clkgate_en, reseting, runstall)
    /// The PWM signal on a pin: from an LEDC channel or a MCPWM operator routed to it.
    pub fn pwm_output(&self, pin: u8) -> Option<(f64, u32)> {
        self.ledc.output(&self.gpio, pin).or_else(|| self.mcpwm.iter().find_map(|pwm| pwm.output(&self.gpio, pin)))
    }
    pub fn core1_control(&self) -> (bool, bool, bool) { let v = self.system.ram.read(0); (v & 2 != 0, v & 4 != 0, v & 1 != 0) }
}

/// What the cache timing reads: SPI0 and the clock selection.
impl crate::cache::Registers for Peripherals {
    fn spi0(&self, offset: u32) -> u32 { self.spi0.read(offset) }
    fn system(&self, offset: u32) -> u32 { self.system.read(offset) }
}

#[cfg(test)]
mod mac_pm_tests {
    use super::*;
    #[test]
    fn tbtt_interrupts_come_each_beacon_interval_early_by_the_early_time() {
        let mut m = WifiMac::new();
        let us = CPU_HZ / 1_000_000;
        m.write(0x35, 0x28, 1 << 31 | 1 << 26);                 // TSF and TBTT on
        m.write(0x35, 0x110, 0x10);                             // the TBTT interrupt enabled
        m.write(0x35, 0x30, 3000 << 16 | 100);                  // 100 TU, 3 ms early
        m.write(0x35, 0x20, 200_000);                           // the first TBTT at TSF 200 ms
        m.write(0x35, 0x0c, 0x100);                             // load it
        assert_eq!(m.read(0x35, 0x0c), 0, "the load strobe clears itself");
        assert_eq!(Device::next_deadline(&m), Some(197_000 * us));
        Device::tick(&mut m, 196_999 * us);
        assert!(!m.irq());
        Device::tick(&mut m, us);
        assert!(m.irq() && m.read(0x35, 0x118) == 0x10, "TBTT 0 is bit 4");
        m.write(0x35, 0x11c, 0x10);
        assert_eq!(Device::next_deadline(&m), Some(102_400 * us), "the next one a beacon interval later");
        assert_eq!(m.read(0x35, 0x000), 197_000, "hal_now counts microseconds");
    }
    #[test]
    fn a_tsf_timer_fires_once_at_its_target() {
        let mut m = WifiMac::new();
        let us = CPU_HZ / 1_000_000;
        m.write(0x35, 0x110, 0x100 >> 2);
        m.write(0x35, 0x70, 5_000);                             // timer 2's target
        m.write(0x35, 0x6c, 1 << 31);                           // armed
        Device::tick(&mut m, 5_000 * us);
        assert_eq!(m.read(0x35, 0x118), 0x40, "timer 2 is bit 6");
        m.write(0x35, 0x11c, 0x40);
        Device::tick(&mut m, 5_000 * us);
        assert!(!m.irq(), "once per arming");
    }
}
