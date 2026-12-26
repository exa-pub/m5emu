//! ESP32-C5 peripherals.
//!
//! Register offsets are from ESP-IDF `components/soc/esp32c5/register/soc/*_reg.h` and
//! `include/soc/*.h` (esp-idf 2ef4b3a9, the commit the README links). Blocks whose layout is the
//! C6's — UART, USB-Serial/JTAG, systimer, timer groups, I2C, GP-SPI, RMT, SPI0/1, AHB DMA, and
//! LP_CLKRST/LP_AON/LP_TIMER/LP_WDT — reuse the C6 and `esp-periph` models unchanged (compared
//! register by register against the C6 headers).

use emu_core::{ClockDomain, ClockTree};
use esp_periph::{fabric::{Clocks, Fabric, Part}, pcnt::Pcnt};
use esp_periph::mac_time::MacTimeBlock;
use esp_periph::regi2c::AnalogRegs;
use esp_periph::{device_set, mmio, Device, DeviceSet, Dispatch, Misc, RegRam, WriteEffect, NO_SOURCE};
use esp_periph::{Aes, Efuse, Gpio, GpSpi, I2s, Ledc, LedcLayout, Mcpwm, Rsa, Sha, Systimer, TimerGroup, Uart, UartLayout, uart::UartPads, UsbSerialJtag, SpiMem};
use esp32c6::periph::{AssistDebug, GdmaC6, LpSys};

/// The CPU clock the model counts in. The C5 runs at up to 240 MHz (`Kconfig.cpu`); ESP-IDF's
/// default for it is 240 MHz.
pub const CPU_HZ: u64 = 240_000_000;
pub const PERIPH_BASE: u32 = 0x6000_0000;
pub const PERIPH_END: u32 = 0x6010_0000;
/// The CPU-subsystem windows: CLINT at 0x2000_0000 (`DR_REG_CLINT_M_BASE`), the CLIC at
/// 0x2080_0000 and its per-interrupt registers at 0x2080_1000 (`soc/clic_reg.h`).
pub const CLINT_BASE: u32 = 0x2000_0000;
pub const CLINT_END: u32 = 0x2001_0000;
pub const CLIC_BASE: u32 = 0x2080_0000;
pub const CLIC_END: u32 = 0x2080_2000;

/// Interrupt sources, numbered by the order of `INTERRUPT_CORE0_*_MAP_REG`
/// (`register/soc/interrupt_matrix_reg.h`). Only the ones a model here can assert are named.
pub mod src {
    pub const WIFI_MAC: usize = 0; pub const WIFI_PWR: usize = 2;
    /// the BLE baseband (`esp32c6::ble_bb`): the controller's `r_ble_phy_init` allocates source 4
    pub const BT_MAC: usize = 4;
    pub const LP_TIMER: usize = 7; pub const PMU: usize = 13; pub const EFUSE: usize = 14; pub const LP_RTC_TIMER: usize = 15;
    pub const LP_WDT: usize = 18;
    /// `INTPRI_CPU_INTR_FROM_CPU_0..3`: the FreeRTOS yield
    pub const FROM_CPU0: usize = 23;
    /// `INTERRUPT_CORE0_SLC0_INTR_MAP_REG` at 0x114
    pub const SLC0: usize = 69;
    pub const GPIO: usize = 31; pub const MSPI: usize = 44; pub const I2S: usize = 45;
    pub const UART0: usize = 47; pub const UART1: usize = 48; pub const LEDC: usize = 49;
    /// `ETS_MCPWM0_INTR_SOURCE` (`soc/interrupts.h`)
    pub const MCPWM0: usize = 65;
    pub const USB_SERIAL_JTAG: usize = 54; pub const RMT: usize = 55; pub const I2C_EXT0: usize = 56;
    pub const TG0_T0: usize = 57; pub const TG0_WDT: usize = 58; pub const TG1_T0: usize = 59; pub const TG1_WDT: usize = 60;
    pub const SYSTIMER_T0: usize = 61; pub const SYSTIMER_T1: usize = 62; pub const SYSTIMER_T2: usize = 63;
    pub const DMA_IN_CH0: usize = 71; pub const DMA_OUT_CH0: usize = 74; pub const GPSPI2: usize = 77;
    pub const AES: usize = 78; pub const SHA: usize = 79; pub const RSA: usize = 80;
    pub const COUNT: usize = 84;
}

/// CLIC lines: 16 internal ones, then the 32 the interrupt matrix drives (IDF routes CPU
/// interrupt n to CLIC id n + 16, `RV_EXTERNAL_INT_OFFSET`).
pub const CLIC_LINES: usize = 48;

/// The interrupt matrix (`INTMTX`, 0x60010000): one map register per source holding the CLIC
/// line it drives (6 bits, `interrupt_clic_ll_route`'s `RV_INT_MASK`), then three status words.
#[derive(emu_snap::Snap)]
pub struct IntMatrix { pub map: [u32; src::COUNT], ram: RegRam, pub status: [u32; 4] }
impl Default for IntMatrix { fn default() -> Self { Self::new() } }
impl IntMatrix {
    pub fn new() -> Self { IntMatrix { map: [0; src::COUNT], ram: RegRam::new(), status: [0; 4] } }
    /// Which CLIC lines the asserted sources drive.
    pub fn lines(&self, status: &[u32; 4]) -> u64 {
        let mut lines = 0u64;
        for (w, &word) in status.iter().enumerate() {
            let mut bits = word;
            while bits != 0 {
                let s = w * 32 + bits.trailing_zeros() as usize;
                bits &= bits - 1;
                if s < src::COUNT { lines |= 1u64 << (self.map[s] & 0x3f); }
            }
        }
        lines
    }
}
impl Device for IntMatrix {
    fn read(&mut self, off: u32) -> u32 {
        match off {
            o if o < src::COUNT as u32 * 4 => self.map[(o / 4) as usize],
            0x150..=0x158 => self.status[((off - 0x150) / 4) as usize],   // INT_STATUS_REG_0..2
            0x7fc => 0x0240_0720,
            _ => self.ram.fallback_read(off),
        }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        match off { o if o < src::COUNT as u32 * 4 => self.map[(o / 4) as usize] = v & 0x3f, _ => self.ram.fallback_write(off, v) }
        WriteEffect::INTMAP
    }
}

/// The CLIC (`soc/clic_reg.h`): `CLIC_INT_CONFIG` (nlbits) at 0x0, `CLIC_INT_INFO` (number of
/// interrupts, CTLBITS) at 0x4, `CLIC_INT_THRESH` at 0x8, and per interrupt a word at 0x1000 +
/// 4i of four byte-registers: IP (bit 0), IE (bit 8), ATTR (bits 23:16: shv, trig, mode) and
/// CTL (bits 31:24, the level/priority, of which the top `nlbits` are implemented).
///
/// A level-triggered interrupt's IP follows its line; an edge-triggered one latches the edge and
/// is cleared by software (ESP-IDF's `rv_utils_intr_edge_ack` writes IP = 0). The CLIC
/// specification also lets hardware clear an edge IP when it vectors the interrupt; whether the
/// C5 does is not documented, so the model leaves that to software (a guess, see the README).
#[derive(emu_snap::Snap)]
pub struct Clic {
    pub(crate) ctrl: [u32; CLIC_LINES],
    pub config: u32,
    pub thresh: u32,
    /// implemented bits of CTL, from the top (`NLBITS` in `soc/clic_reg.h`: 3 on the C5)
    pub ctl_bits: u32,
    /// external line levels, bit = CLIC id
    pub lines: u64,
    /// the interrupts both pending and enabled (IP and IE), bit = CLIC id: what `pending` chooses
    /// from, kept with `ctrl`
    ready: u64,
    ram: RegRam,
}
impl Clic {
    pub fn new(ctl_bits: u32) -> Self { Clic { ctrl: [0; CLIC_LINES], config: 0, thresh: 0, ctl_bits, lines: 0, ready: 0, ram: RegRam::new() } }
    /// The core's reset: "Each RISC-V core has a built-in dedicated core-local interrupt controller"
    /// (P4 TRM 2.1), so its registers go back to their reset values; that they do is inferred from
    /// that and from the ROM, which a second start with the old enables does not get through. The
    /// lines are the interrupt matrix's and stay.
    pub fn reset(&mut self) { let lines = self.lines; *self = Clic::new(self.ctl_bits); self.set_lines(lines); }
    fn ctl_mask(&self) -> u32 { (0xff00u32 >> self.ctl_bits) & 0xff }
    fn edge(&self, i: usize) -> bool { (self.ctrl[i] >> 17) & 1 != 0 }
    /// New line levels from the matrix: a level line's IP follows, an edge line latches. Only
    /// the lines that moved can change an IP: a level line's IP equals its line already (`write`
    /// keeps that too).
    pub fn set_lines(&mut self, lines: u64) {
        let rising = lines & !self.lines;
        let falling = !lines & self.lines;
        self.lines = lines;
        let mut moved = (rising | falling) & ((1u64 << CLIC_LINES) - 1);
        while moved != 0 {
            let i = moved.trailing_zeros() as usize;
            moved &= moved - 1;
            let bit = 1u64 << i;
            if self.edge(i) {
                let falling_trig = (self.ctrl[i] >> 18) & 1 != 0;
                if (if falling_trig { falling } else { rising }) & bit != 0 { self.ctrl[i] |= 1; }
            } else {
                self.ctrl[i] = (self.ctrl[i] & !1) | (lines & bit != 0) as u32;
            }
            self.note(i);
        }
    }
    fn note(&mut self, i: usize) {
        let c = self.ctrl[i];
        if c & 1 != 0 && c & (1 << 8) != 0 { self.ready |= 1 << i } else { self.ready &= !(1 << i) }
    }
    /// The interrupt the hart sees: the enabled, pending one of the highest level, the highest id
    /// among equals, as `riscv_rv32::state::clic_irq`.
    pub fn pending(&self) -> Option<u32> {
        let low = 0xffu32 >> self.ctl_bits;
        let mut best: Option<(u32, usize)> = None;
        let mut ready = self.ready;
        while ready != 0 {
            let i = ready.trailing_zeros() as usize;
            ready &= ready - 1;
            let c = self.ctrl[i];
            let level = ((c >> 24) & self.ctl_mask()) | low;
            if best.is_none_or(|(l, _)| level >= l) { best = Some((level, i)); }
        }
        best.map(|(level, i)| riscv_rv32::state::clic_irq(i as u32, level as u8, self.ctrl[i] & (1 << 16) != 0))
    }
    pub fn read(&self, off: u32) -> u32 {
        match off {
            0x0 => self.config,
            // NUM_INT 48, VERSION 0, CTLBITS = nlbits
            0x4 => CLIC_LINES as u32 | self.ctl_bits << 21,
            0x8 => self.thresh,
            0x1000..=0x1fff if ((off - 0x1000) / 4) < CLIC_LINES as u32 => self.ctrl[((off - 0x1000) / 4) as usize],
            _ => self.ram.read(off),
        }
    }
    pub fn write(&mut self, off: u32, v: u32) {
        match off {
            0x0 => self.config = v,
            0x8 => self.thresh = v,
            0x1000..=0x1fff if ((off - 0x1000) / 4) < CLIC_LINES as u32 => {
                let i = ((off - 0x1000) / 4) as usize;
                let low = 0xffu32 >> self.ctl_bits;
                let ctl = ((v >> 24) & self.ctl_mask()) | low;
                let mut c = (v & 0x00ff_0101) | ctl << 24;
                // a level line's IP is the line; an edge line's IP is what software leaves
                if !self.edge_of(c) { c = (c & !1) | ((self.lines >> i) & 1) as u32; }
                self.ctrl[i] = c;
                self.note(i);
            }
            _ => self.ram.write(off, v),
        }
    }
    fn edge_of(&self, c: u32) -> bool { (c >> 17) & 1 != 0 }
}

/// The CLINT of a hart with a CLIC (TRM "Core-Local Interrupts"; `soc/clint_reg.h`,
/// <https://github.com/espressif/esp-idf/blob/bd705822bf0032c862422c999a8ef7d89bdff617/components/soc/esp32c5/include/soc/clint_reg.h>):
/// MSIP at 0 is the level of CLIC interrupt 3. The machine timer (0x4000, 0xBFF8) is not modelled:
/// its registers read back, it does not count and interrupt 7 never comes.
#[derive(emu_snap::Snap)]
pub struct Clint { msip: bool, ram: RegRam }
impl Default for Clint { fn default() -> Self { Self::new() } }
impl Clint {
    pub fn new() -> Self { Clint { msip: false, ram: RegRam::new() } }
    /// The CLIC's lines: the matrix drives 16 and up, the CLINT those below.
    pub fn lines(&self, matrix: u64) -> u64 { matrix & !0xffff | (self.msip as u64) << 3 }
    pub fn read(&self, off: u32) -> u32 { if off == 0 { self.msip as u32 } else { self.ram.read(off) } }
    pub fn write(&mut self, off: u32, v: u32) { if off == 0 { self.msip = v & 1 != 0 } else { self.ram.write(off, v) } }
}

/// INTPRI (0x600C5000) is reduced to the four software-interrupt latches on the C5
/// (`INTPRI_CPU_INTR_FROM_CPU_0..3_REG` at 0x90..0x9c); they are interrupt sources 23..26.
#[derive(emu_snap::Snap)]
pub struct IntPri { pub sw_int: u32, ram: RegRam }
impl Default for IntPri { fn default() -> Self { Self::new() } }
impl IntPri { pub fn new() -> Self { IntPri { sw_int: 0, ram: RegRam::new() } } }
impl Device for IntPri {
    fn read(&mut self, off: u32) -> u32 { match off { 0x90..=0x9c => (self.sw_int >> ((off - 0x90) / 4)) & 1, _ => self.ram.fallback_read(off) } }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        match off {
            0x90..=0x9c => { let b = (off - 0x90) / 4; if v & 1 != 0 { self.sw_int |= 1 << b } else { self.sw_int &= !(1 << b) } }
            _ => self.ram.fallback_write(off, v),
        }
        WriteEffect::NONE
    }
    fn irq_sources(&self) -> u64 { (self.sw_int & 0xf) as u64 }
}

/// The L1 cache controller (`register/soc/cache_reg.h`): the ROM and the bootloader start a
/// freeze, lock, sync, preload or autoload and poll for its DONE bit. Operations complete at
/// once; configuration reads back.
#[derive(emu_snap::Snap)]
pub struct Cache { ram: RegRam }
impl Default for Cache { fn default() -> Self { Self::new() } }
impl Device for Cache {
    fn read(&mut self, off: u32) -> u32 {
        let v = self.ram.read(off);
        match off {
            0x028 => if v & (1 << 16) != 0 { v | (1 << 18) } else { v & !(1 << 18) },   // L1_CACHE_FREEZE_CTRL: DONE follows ENA
            0x084 => (v & !0x3) | (1 << 2),                                             // LOCK_CTRL: LOCK/UNLOCK_ENA self-clear, LOCK_DONE
            0x094 => (v & !0xf) | (1 << 4),                                             // SYNC_CTRL: the four ENA bits self-clear, SYNC_DONE
            0x0bc | 0x0d4 => (v & !1) | (1 << 1),                                       // L1_ICACHE2 / L1_CACHE PRELOAD_CTRL: PRELOAD_DONE
            0x108 | 0x130 => v | (1 << 1),                                              // AUTOLOAD_CTRL: AUTOLOAD_DONE
            _ => self.ram.fallback_read(off),
        }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        match off { 0x028 | 0x084 | 0x094 | 0x0bc | 0x0d4 | 0x108 | 0x130 => self.ram.write(off, v), _ => self.ram.fallback_write(off, v) }
        WriteEffect::NONE
    }
}
impl Cache { pub fn new() -> Self { Cache { ram: RegRam::new() } } }

/// `PCR_*_CONF` registers with READY bits (`register/soc/pcr_reg.h`): a block reports ready
/// while its reset (bit 1, `*_RST_EN`) is released.
const PCR_READY: &[(u32, u32)] = &[
    (0x00, 1 << 2), (0x0c, 1 << 2), (0x18, 1 << 3), (0x28, 1 << 2), (0x30, 1 << 2), (0x38, 1 << 2), (0x48, 1 << 2),
    (0x54, 7 << 2), (0x60, 7 << 2), (0x6c, 1 << 2), (0x74, 3 << 2), (0x94, 1 << 2), (0x98, 1 << 2), (0x9c, 1 << 2),
    (0xa0, 1 << 2), (0xa4, 1 << 2), (0xac, 1 << 2), (0xc4, 1 << 2), (0xcc, 1 << 2), (0xd0, 1 << 2), (0xd4, 1 << 2),
    (0xdc, 1 << 2), (0xe4, 1 << 2), (0xe8, 1 << 2), (0xec, 1 << 2), (0x164, 1 << 2), (0x16c, 1 << 2), (0x170, 1 << 2),
];

/// PCR: clock and reset configuration reads back. The fields the clock code derives frequencies
/// from read their silicon values: the C5's crystal is 48 MHz (`SOC_XTAL_SUPPORT_48M`; the
/// register header's default of 40 is the C6's), the SPLL 480 MHz. `BUS_CLOCK_UPDATE` (0x144)
/// completes at once.
#[derive(emu_snap::Snap)]
pub struct Pcr { ram: RegRam }
impl Default for Pcr { fn default() -> Self { Self::new() } }
impl Pcr {
    /// PCR_CTRL_32K_CONF (0x130): the clock the timer groups' calibration measures
    const CTRL_32K: u32 = 0x130;
    /// PCR_PWM_CLK_CONF's DIV_NUM leaves reset at 4, the timer groups' clocks on (`pcr_reg.h`).
    pub fn new() -> Self {
        let mut ram = RegRam::new();
        ram.write(0xa8, 4 << 12);
        ram.write(Self::CTRL_32K, 7 << 8);
        for o in [0x58, 0x5c, 0x64, 0x68] { ram.write(o, 1 << 22); }
        Pcr { ram }
    }
    pub fn read(&self, off: u32) -> u32 {
        let v = self.ram.read(off);
        match off {
            0x110 => (v & 0x0003_0000) | 48 << 24 | 2 << 8 | 1 << 31,   // SYSCLK_CONF: XTAL 48 MHz, HS_DIV_NUM 2, SOC_CLK_SEL as written
            0x124 => 480 << 8 | 20,                                    // SYSCLK_FREQ_QUERY_0: SPLL 480 MHz, FOSC 20 MHz (a guess, see the README)
            0x144 => v & !1,                                           // BUS_CLK_UPDATE
            0xffc => 0x0240_0720,
            // LEDC_SCLK_CONF, I2S_{TX,RX}_CLKM_CONF / _DIV_CONF: `Peripherals::write32` carries them into the models
            // the timer groups' clocks, CTRL_32K_CONF the same
            0x04c | 0x058 | 0x05c | 0x064 | 0x068 | 0x078..=0x084 | 0x0a8 | Self::CTRL_32K => v,
            _ => match PCR_READY.iter().find(|&&(o, _)| o == off) {
                Some(&(_, ready)) => if v & 2 == 0 { v | ready } else { v & !ready },
                None => self.ram.fallback_read(off),
            },
        }
    }
}
impl Device for Pcr {
    fn read(&mut self, off: u32) -> u32 { Pcr::read(self, off) }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        match off {
            0x110 | 0x144 | 0x04c | 0x058 | 0x05c | 0x064 | 0x068 | 0x078..=0x084 | Self::CTRL_32K => self.ram.write(off, v),
            o if PCR_READY.iter().any(|&(r, _)| r == o) => self.ram.write(off, v),
            _ => self.ram.fallback_write(off, v),
        }
        WriteEffect::NONE
    }
}

/// The analog I2C master (`LP_I2C_ANA_MST`, 0x600B2400): CTRL (0x0) takes [7:0] the slave block,
/// [15:8] the register, [23:16] the data and [24] write; a read's byte lands in DATA (0x8). The
/// PLL, bias and RF trim registers behind it are `esp_periph::regi2c`'s.
#[derive(emu_snap::Snap)]
pub struct AnaMst { ram: RegRam, regs: AnalogRegs }
impl Default for AnaMst { fn default() -> Self { Self::new() } }
impl AnaMst { pub fn new() -> Self { AnaMst { ram: RegRam::new(), regs: Default::default() } } }
impl Device for AnaMst {
    fn read(&mut self, off: u32) -> u32 {
        match off {
            0x0 => self.ram.read(0) & !(1 << 25),                       // never busy
            0x8 => (self.ram.read(8) & !0xff) | self.regs.read(self.ram.read(0), 0) as u32,
            _ => self.ram.fallback_read(off),
        }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        if off == 0 { self.regs.request(v); }
        if off == 0 || off == 8 { self.ram.write(off, v) } else { self.ram.fallback_write(off, v) }
        WriteEffect::NONE
    }
}

/// The C5's GPIO matrix has the C6's function but a new register layout
/// (`register/soc/gpio_reg.h`): enable at 0x34, input at 0x64, status at 0x74, the pin registers
/// at 0xd4, the input selection at 0x2d4 (7-bit pin field, invert at bit 7, matrix select at
/// bit 8) and the output selection at 0xad4 (9-bit signal, output-enable select at bit 10). This
/// maps it onto the shared model's layout.
#[derive(emu_snap::Snap)]
pub struct GpioC5(pub Gpio);
pub const GPIO_PINS: u32 = 29;
impl GpioC5 {
    /// The strapping pins latch 0x18 on a board that boots from flash: bit 4 (GPIO28, BOOT) high
    /// selects SPI boot in the ROM's `main` (bits 4:3 = 01 is download mode); GPIO27 is pulled
    /// up too on the boards here (a guess from their schematics).
    pub fn new() -> Self { let mut g = Gpio::new(); g.func_out_sel.fill(256); g.func_in_sel.fill(0x60); g.input_select = 0x100; g.constant_one = 0x40; g.latch_straps(0x18); GpioC5(g) }
    fn map(off: u32) -> Option<u32> {
        Some(match off {
            0x00 => 0x38,                                           // STRAP
            0x04..=0x18 => off,                                     // OUT, OUT1 and their W1TS/W1TC
            0x34..=0x48 => off - 0x14,                              // ENABLE, ENABLE1 and their W1TS/W1TC
            0x64 | 0x68 => off - 0x28,                              // IN, IN1
            0x74..=0x88 => off - 0x30,                              // STATUS, STATUS1 and their W1TS/W1TC
            0xa4 => 0x5c, 0xac => 0x68,                             // PROCPU_INT, PROCPU_INT1
            0xd4..=0x144 if (off - 0xd4) / 4 < GPIO_PINS => off - 0xd4 + 0x74,
            0x2d4..=0x6d0 => off - 0x2d4 + 0x154,                    // FUNCn_IN_SEL_CFG, n < 256
            0xad4..=0xb44 => off - 0xad4 + 0x554,                    // FUNCn_OUT_SEL_CFG, n < 29
            _ => return None,
        })
    }
}
impl Default for GpioC5 { fn default() -> Self { Self::new() } }
impl Device for GpioC5 {
    fn read(&mut self, off: u32) -> u32 {
        match off {
            0xdfc => 0x0240_0720,
            _ => match Self::map(off) { Some(o) => self.0.read(o), None => { mmio::unmodelled(); self.0.read(0x700 + off) } },
        }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        match Self::map(off) { Some(o) => Device::write(&mut self.0, o, v), None => { mmio::unmodelled(); Device::write(&mut self.0, 0x700 + off, v) } }
    }
    fn irq_sources(&self) -> u64 { Device::irq_sources(&self.0) }
}

/// The AHB DMA (0x60080000): the C6's GDMA register layout (three channels of 0xc0 bytes from
/// 0x70, interrupt registers in front), except that a link register only holds the control bits
/// — OUT: STOP 0, START 1, RESTART 2; IN: AUTO_RET 0, STOP 1, START 2, RESTART 3 — and the
/// descriptor address is a full 32-bit word of its own (`AHB_DMA_IN_LINK_ADDR_CHn` at 0x3ac,
/// `OUT_LINK_ADDR_CHn` at 0x3b8, `register/soc/ahb_dma_reg.h`), so descriptors may sit in PSRAM.
#[derive(emu_snap::Snap)]
pub struct AhbDma { pub inner: GdmaC6, pub in_addr: [u32; 3], pub out_addr: [u32; 3] }
impl Default for AhbDma { fn default() -> Self { Self::new() } }
impl AhbDma { pub fn new() -> Self { let mut inner = GdmaC6::new(); for c in &mut inner.gdma.inp { c.link = 1; } AhbDma { inner, in_addr: [0; 3], out_addr: [0; 3] } } }
impl Device for AhbDma {
    fn read(&mut self, off: u32) -> u32 {
        match off {
            0x3ac..=0x3b4 => self.in_addr[((off - 0x3ac) / 4) as usize],
            0x3b8..=0x3c0 => self.out_addr[((off - 0x3b8) / 4) as usize],
            // the control bits clear themselves; PARK (IN bit 4, OUT bit 3) while the channel is idle
            o if (0x70..0x70 + 3 * 0xc0).contains(&o) && (o - 0x70) % 0xc0 == 0x10 => { let c = &self.inner.gdma.inp[((o - 0x70) / 0xc0) as usize]; (c.link & 1) | (!c.running as u32) << 4 }
            o if (0x70..0x70 + 3 * 0xc0).contains(&o) && (o - 0x70) % 0xc0 == 0x70 => (!self.inner.gdma.out[((o - 0x70) / 0xc0) as usize].running as u32) << 3,
            _ => Device::read(&mut self.inner, off),
        }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        match off {
            0x3ac..=0x3b4 => self.in_addr[((off - 0x3ac) / 4) as usize] = v,
            0x3b8..=0x3c0 => self.out_addr[((off - 0x3b8) / 4) as usize] = v,
            o if (0x70..0x70 + 3 * 0xc0).contains(&o) && matches!((o - 0x70) % 0xc0, 0x10 | 0x70) => {
                let n = ((o - 0x70) / 0xc0) as usize;
                if (o - 0x70) % 0xc0 == 0x10 {
                    let (c, addr) = (&mut self.inner.gdma.inp[n], self.in_addr[n]);
                    c.link = v & 1;                          // INLINK_AUTO_RET
                    if v & (1 << 2) != 0 { c.rx_eof_pos = 0; c.link_start(addr); } else if v & (1 << 3) != 0 { c.link_restart(addr); }
                    if v & (1 << 1) != 0 { c.link_stop(); }
                } else {
                    let (c, addr) = (&mut self.inner.gdma.out[n], self.out_addr[n]);
                    if v & (1 << 1) != 0 { c.link_start(addr); } else if v & (1 << 2) != 0 { c.link_restart(addr); }
                    if v & 1 != 0 { c.link_stop(); }
                }
            }
            _ => { Device::write(&mut self.inner, off, v); }
        }
        WriteEffect::NONE
    }
    fn irq_sources(&self) -> u64 { Device::irq_sources(&self.inner) }
    fn debug(&mut self, on: bool) { Device::debug(&mut self.inner, on) }
}

/// The AXI DMA of the P4 (0x5008_A000) and the S31 (0x2034_8000), the same layout in both
/// (`register/soc/axi_dma_reg.h`), which their GP-SPI2 and GP-SPI3 use (ESP-IDF writes
/// `AXI_DMA_OUT_PERI_SEL_CHn` = 1 for SPI2, 2 for SPI3 on the S31: `hal/gdma_channel.h`): three IN
/// channels of 0x68 bytes from 0x000 and three OUT channels from 0x138, each with its interrupt
/// registers in front (RAW, ST, ENA, CLR), CONF0, CONF1, FIFO status, POP/PUSH, LINK1 (the control
/// bits: IN AUTO_RET 0, STOP 1, START 2, RESTART 3; OUT STOP 0, START 1, RESTART 2) and LINK2
/// (the descriptor's full address), then STATE, the EOF descriptors, DSCR, BF0, BF1, PRI and
/// PERI_SEL at +0x44. The same IP as the AHB DMA in another layout: the model is the C5's
/// (`esp32c5::periph::AhbDma`), each register moved to where that model keeps it. The CRC
/// registers after PERI_SEL and the arbiter's weights read back as written.
#[derive(emu_snap::Snap)]
pub struct AxiDma { pub dma: AhbDma, ram: RegRam }
impl Default for AxiDma { fn default() -> Self { Self::new() } }
impl AxiDma {
    pub fn new() -> Self { let mut dma = AhbDma::new(); dma.inner.gdma.fifo_empty = esp_periph::gdma::FIFO_AXI; AxiDma { dma, ram: RegRam::new() } }
    /// The channel whose IN_CONF0 `off` is.
    fn in_conf0(off: u32) -> Option<u32> { (off < 0x138 && off % 0x68 == 0x10).then_some(off / 0x68) }
    /// The AHB DMA model's offset of an AXI DMA register, or None when it only reads back.
    pub fn map(off: u32) -> Option<u32> {
        let (tx, rel) = if off >= 0x138 { (true, off - 0x138) } else { (false, off) };
        let (n, k) = (rel / 0x68, rel % 0x68);
        if n >= 3 || off >= 0x138 + 3 * 0x68 { return None; }
        let base = 0x70 + 0xc0 * n + if tx { 0x60 } else { 0 };
        match k {
            0x00..=0x0c => Some(if tx { 0x30 } else { 0 } + 0x10 * n + k),   // INT_RAW, ST, ENA, CLR
            0x10..=0x1c => Some(base + k - 0x10),                              // CONF0, CONF1, FIFO, POP/PUSH
            0x20 => Some(base + 0x10),                                         // LINK1: the control bits
            0x24 => Some(if tx { 0x3b8 } else { 0x3ac } + 4 * n),              // LINK2: the address
            0x28..=0x44 => Some(base + k - 0x14),                              // STATE .. PERI_SEL
            _ => None,
        }
    }
}
impl Device for AxiDma {
    fn read(&mut self, off: u32) -> u32 {
        if Self::in_conf0(off).is_some() { return self.ram.read(off) & !1; }
        match Self::map(off) { Some(o) => Device::read(&mut self.dma, o), None => self.ram.fallback_read(off) }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        if let Some(n) = Self::in_conf0(off) {
            // IN_RST 0 as in the AHB DMA, but MEM_TRANS_EN is bit 2, not 4
            self.ram.write(off, v);
            Device::write(&mut self.dma, 0x70 + 0xc0 * n, v & 1 | (v >> 2 & 1) << 4);
            return WriteEffect::NONE;
        }
        match Self::map(off) { Some(o) => { Device::write(&mut self.dma, o, v); } None => self.ram.fallback_write(off, v) }
        WriteEffect::NONE
    }
    fn irq_sources(&self) -> u64 { Device::irq_sources(&self.dma) }
    fn debug(&mut self, on: bool) { Device::debug(&mut self.dma, on) }
}

/// IO_MUX (0x60090000): one register per pad at 4 × n (`IO_MUX_GPIOn_REG`, `register/soc/io_mux_reg.h`;
/// the C6 starts at 4). Stored at 4 + 4 × n, where the shared pin-route decoder
/// (`esp_soc::pins`) looks, and the pulls (FUN_PU bit 8, FUN_PD bit 7) go to the GPIO model.
#[derive(emu_snap::Snap)]
pub struct IoMuxC5(pub RegRam);
impl IoMuxC5 {
    /// The register of pad `pin` as the shared decoder reads it.
    pub fn pad(&self, pin: u8) -> u32 { self.0.read(4 + 4 * pin as u32) }
}
impl Device for IoMuxC5 {
    fn read(&mut self, off: u32) -> u32 { if off == 0x1fc { 0x0240_0720 } else if off < 4 * GPIO_PINS { self.0.read(off + 4) } else { self.0.fallback_read(off + 4) } }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { if off < 4 * GPIO_PINS { self.0.write(off + 4, v) } else { self.0.fallback_write(off + 4, v) } WriteEffect::NONE }
}

/// The eFuse controller: the shared model with the C5's register positions. The command
/// register moved to 0x1d8 (`EFUSE_CMD_REG`); `EFUSE_RD_MAC_SYS2` (0x4c)
/// holds the wafer revision ([3:0] minor, [5:4] major), the block revision ([10:8], [12:11]),
/// FLASH_CAP [15:13], PSRAM_CAP [21:19] and PKG_VERSION [28:26].
#[derive(emu_snap::Snap)]
pub struct EfuseC5(pub Efuse);
impl EfuseC5 {
    /// A production chip: wafer v1.0 (`min_chip_rev_full` 100 in the images the boards ship),
    /// block version v0.1 (a guess), `psram_cap` as given.
    pub fn new(mac: [u8; 6], psram_cap: u32) -> Self {
        let mut e = Efuse::new(mac).with_cmd(0x1d8);
        e.write(0x48, (mac[0] as u32) << 8 | mac[1] as u32);
        e.write(0x4c, 1 << 4 | 1 << 8 | (psram_cap & 7) << 19);
        EfuseC5(e)
    }
}
impl Device for EfuseC5 {
    fn read(&mut self, off: u32) -> u32 {
        match off {
            0x198 => 0x0240_0720,
            _ => self.0.read(off),
        }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { self.0.write(off, v); WriteEffect::NONE }
}

/// The always-on LP blocks are the C6's (`esp32c6::periph::LpSys`: reset cause, software reset,
/// RTC timer, store registers, watchdog), except that `LP_TIMER_MAIN_TIMER_UPDATE` moved from
/// bit 28 to bit 27 of `LP_TIMER_UPDATE` (`register/soc/lp_timer_reg.h`).
#[derive(emu_snap::Snap)]
pub struct LpSysC5(pub LpSys);
impl Device for LpSysC5 {
    fn read(&mut self, off: u32) -> u32 { match off { 0xc10 => self.0.read(off) & !(1 << 27), _ => self.0.read(off) } }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        if off == 0xc10 && v & (1 << 27) != 0 { self.0.time_latch = self.0.slow_ticks; }
        self.0.write(off, v);
        WriteEffect::NONE
    }
    fn clock(&self) -> Option<ClockDomain> { Some(ClockDomain::RtcSlow) }
    fn tick(&mut self, ticks: u64) { self.0.tick_slow(ticks, false); }
    fn has_deadline(&self) -> bool { true }
    fn next_deadline(&self) -> Option<u64> { Device::next_deadline(&self.0) }
    fn irq_sources(&self) -> u64 { Device::irq_sources(&self.0) }
}

/// The SPI flash/PSRAM controllers are the shared `SpiMem`; the C5 reports its AXI FIFOs empty in
/// `SPI_SMEM_AXI_ADDR_CTRL` (0x178, bits 31:26, `register/soc/spi_mem_c_reg.h`), which the ROM's
/// `SPI_init` polls before touching the flash (the C6 has these bits at 0x170).
#[derive(emu_snap::Snap)]
pub struct SpiMemC5(pub SpiMem);
impl Device for SpiMemC5 {
    fn read(&mut self, off: u32) -> u32 {
        match off {
            0x178 => 0xfc00_0000,
            _ => Device::read(&mut self.0, off),
        }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { Device::write(&mut self.0, off, v) }
    fn debug(&mut self, on: bool) { Device::debug(&mut self.0, on) }
}

/// LPPERI (0x600B2800): `LPPERI_RNG_DATA` (0x8) and `RNG_DATA_SYNC` (0x28, `WDEV_RND_REG`).
pub use esp_periph::Rng;

/// A timer group at reset: the 48 MHz crystal clocks its timer and watchdog and is what the
/// calibration counts.
fn timer_group() -> TimerGroup {
    let mut g = TimerGroup::with_wdt(2, (48, 80));
    g.set_timer_clock(0, 48_000_000);
    g.xtal_hz = 48_000_000;
    g
}

#[derive(emu_snap::Snap)]
pub struct Peripherals {
    /// the signals between the peripherals and the pads (`esp_periph::fabric`), and the I2S clocks on
    /// them
    pub fabric: Fabric,
    pub i2s_clocks: Clocks,
    /// PCNT, the pulse counters
    pub pcnt: Pcnt,
    /// APB_SARADC (0x6000E000): the C6's one-shot controller, ADC1 channel n on GPIO n + 1
    pub adc: esp_periph::sar_adc::SarAdc,
    /// RMT (0x60006000): the C6's model (`esp32c6::periph::RmtC6`)
    pub rmt: esp32c6::periph::RmtC6,
    pub uart: [Uart; 2],
    pub usb: UsbSerialJtag,
    pub systimer: Systimer,
    pub timg: [TimerGroup; 2],
    pub gpio: GpioC5,
    pub io_mux: IoMuxC5,
    pub i2c: esp_periph::i2c::I2c,
    pub efuse: EfuseC5,
    pub spi0: SpiMemC5,
    pub spi1: SpiMemC5,
    pub gdma: AhbDma,
    pub spi2: GpSpi,
    pub sha: Sha,
    /// LEDC (0x60007000): the C6's channel and timer registers; its clock from PCR (below)
    pub ledc: Ledc,
    /// MCPWM (0x60014000): the C6's registers up to 0x124 (`mcpwm_reg.h`), outputs from matrix
    /// signal 80 (`PWM0_OUT0A_IDX`); its clock from PCR (below)
    pub mcpwm: Mcpwm,
    /// I2S0 (0x6000C000): the S3's model; its clock dividers are mirrored in from PCR
    pub i2s: I2s,
    /// the SDIO slave (the C6's IP at the same addresses, `reg_base.h`): a host's co-processor
    pub sdio: esp_periph::sdio_slave::SdioSlave,
    /// MODEM0 (0x600A0000, 48 KB): the PHY's calibration handshakes (`modem.rs`)
    pub modem: crate::modem::Modem,
    /// the BLE baseband's control block (0x600A1000, `bt.rs`)
    pub ble: esp32c6::ble_bb::BleBb,
    /// the modem's LP timer (0x600AD000, `bt.rs`): the BLE controller's sleep clock
    pub modem_lp_timer: crate::bt::ModemLpTimer,
    /// the BLE controller's block cipher and resolving-list search (0x600A9800), the C6's engine
    pub ble_sec: esp32c6::ble_sec::BleSec,
    /// the 802.11 MAC (0x600A4000), the C6's model (`wifi.rs`)
    pub wifi_mac: esp32c6::wifi::WifiMac,
    /// the MAC's TSF, TBTT and TSF timers
    pub wifi_time: MacTimeBlock,
    pub aes: Aes,
    pub rsa: Rsa,
    pub ecc: esp_periph::ecc::Ecc,
    pub intmtx: IntMatrix,
    pub intpri: IntPri,
    pub clic: Clic,
    pub cache: Cache,
    pub lpsys: LpSysC5,
    /// REGDMA (`esp_periph::regdma`)
    pub pau: esp_periph::regdma::Pau,
    /// sleep and wake-up (`esp_periph::pmu`)
    pub pmu: esp_periph::pmu::Pmu,
    /// UARTs that received during the sleep, as wake-up sources
    pub pmu_events: u32,
    pub pcr: Pcr,
    pub ana_mst: AnaMst,
    /// the HP analog I2C master in the modem block (0x600AF800), the C6's: BBPLL calibration,
    /// bias and RF trim (the bootloader polls `ANA_CONF0.BBPLL_CAL_DONE` at +0x18 bit 24)
    pub i2c_ana_mst: esp32c6::periph::AnaMst,
    pub assist_debug: AssistDebug,
    pub rng: Rng,
    pub clint: Clint,
    pub misc: Misc,
    pub spi_exec: bool,
    clock: ClockTree<4>,
    last_status: [u32; 4],
}

// Every peripheral, where it sits (4 KB block number from 0x60000000, `register/soc/reg_base.h`),
// and its interrupt sources.
device_set! { Peripherals; inline always; clock: (clock) CPU_HZ, [(ClockDomain::Systimer, 15), (ClockDomain::Apb, 3), (ClockDomain::RtcSlow, 1600), (ClockDomain::Cpu, 1)];
    0x12 "PCNT" (pcnt) => [66];
    0x00 "UART0" (uart[0]) => [src::UART0];
    0x01 "UART1" (uart[1]) => [src::UART1];
    0x02 "SPI0" (spi0) => [];
    0x03 "SPI1" (spi1) => [];
    0x04 "I2C0" (i2c) => [src::I2C_EXT0];
    0x06 "RMT" (rmt) => [src::RMT];
    0x0e "APB_SARADC" (adc) => [];
    0x07 "LEDC" optional (ledc) => [src::LEDC];
    0x14 "MCPWM" optional (mcpwm) => [src::MCPWM0];
    0x0c "I2S0" (i2s) => [src::I2S];
    0x08 "TIMG0" (timg[0]) => [src::TG0_T0, NO_SOURCE, src::TG0_WDT];
    0x09 "TIMG1" (timg[1]) => [src::TG1_T0, NO_SOURCE, src::TG1_WDT];
    0x0a "SYSTIMER" (systimer) => [src::SYSTIMER_T0, src::SYSTIMER_T1, src::SYSTIMER_T2];
    0x0f "USB_SERIAL_JTAG" (usb) => [src::USB_SERIAL_JTAG];
    0x10 "INTMTX" (intmtx) => [];
    0x16 "HINF" (sdio) => [src::SLC0];
    0x17 "SLC" alias (sdio) delta 0x1000 => [];
    0x18 "SLCHOST" alias (sdio) delta 0x2000 => [];
    // three channels; the model numbers its sources out 0..4 then in 0..4
    0x80 "AHB_DMA" (gdma) => [src::DMA_OUT_CH0, src::DMA_OUT_CH0 + 1, src::DMA_OUT_CH0 + 2, NO_SOURCE, NO_SOURCE, src::DMA_IN_CH0, src::DMA_IN_CH0 + 1, src::DMA_IN_CH0 + 2, NO_SOURCE, NO_SOURCE];
    0x81 "SPI2" (spi2) => [src::GPSPI2];
    0x88 "AES" (aes) => [src::AES];
    0x89 "SHA" (sha) => [];
    0x8a "RSA" (rsa) => [src::RSA];
    0x8b "ECC" (ecc) => [81];
    0x90 "IO_MUX" (io_mux) => [];
    0x91 "GPIO" (gpio) => [src::GPIO];
    0x96 "PCR" (pcr) => [];
    0xa0 "MODEM0" (modem) => [];
    0xa1 "BLE" optional (ble) => [src::BT_MAC];
    0xa9 "BLE_SEC" (ble_sec) delta -0x800 @ 0x800..=0x8ff => [];
    0xad "MODEM_LP_TIMER" (modem_lp_timer) @ 0x000..=0x7ff => [];
    0xad "WIFI_TIME" (wifi_time) delta -0x800 @ 0x800..=0xfff => [src::WIFI_PWR];
    0xa4 "WIFI_MAC" (wifi_mac) => [src::WIFI_MAC];
    0xaf "I2C_ANA_MST" (i2c_ana_mst) delta -0x800 @ 0x800..=0xfff => [];
    // the LP address space: the four always-on blocks are one device, at the C6's offsets
    0x93 "PAU" (pau) => [33];
    0xb0 "PMU" (pmu) @ 0x000..=0x3ff => [src::PMU];
    0xb0 "LP_CLKRST" (lpsys) delta -0x400 @ 0x400..=0x7ff => [src::LP_RTC_TIMER, src::LP_WDT];
    0xb0 "LP_TIMER" alias (lpsys) @ 0xc00..=0xfff => [];
    0xb1 "LP_AON" alias (lpsys) delta 0x400 @ 0x000..=0x3ff => [];
    0xb1 "LP_WDT" alias (lpsys) delta -0x400 @ 0xc00..=0xfff => [];
    0xb2 "LP_I2C_ANA_MST" (ana_mst) delta -0x400 @ 0x400..=0x7ff => [];
    0xb2 "LPPERI_RNG" (rng) @ 0x808..=0x80b => [];
    0xb2 "LPPERI_RNG_SYNC" alias (rng) delta -0x20 @ 0x828..=0x82b => [];
    0xb4 "EFUSE" (efuse) delta -0x800 @ 0x800..=0xbff => [];
    0xc2 "BUS_MONITOR" (assist_debug) => [];
    0xc5 "INTPRI" (intpri) => [src::FROM_CPU0, src::FROM_CPU0 + 1, src::FROM_CPU0 + 2, src::FROM_CPU0 + 3];
    0xc8 "CACHE" (cache) => [];
}

impl DeviceSet for Peripherals {
    const BASE: u32 = PERIPH_BASE;
    fn regspec() -> &'static [esp_periph::regcheck::RegSpec] { esp_periph::regspec!("regspec.txt") }
    fn block_name(block: u32) -> &'static str { Peripherals::block_name(block) }
    fn misc(&self) -> &Misc { &self.misc }
    fn misc_mut(&mut self) -> &mut Misc { &mut self.misc }
    fn pre_access(&mut self, block: u32, off: u32, write: bool) {
        if block == 0x91 && !write && matches!(off, 0x64 | 0x68) { self.show_signals(); }                   // GPIO_IN, IN1
        if block == 0x0e { self.adc.now_cycles = self.clock.cycles(); self.show_signals(); self.adc.analog.pads = { let (high, half, _) = self.gpio.0.analog_levels(); (high, half) }; }
        if block == 0xb2 { self.rng.now = self.clock.cycles() as u32; }
        if block == 0xa1 && !self.ble.enabled() { self.ble.enable_at(self.clock.cycles() / 15); mmio::Dispatch::refresh_optional(self, 0xa1); }
    }
}

impl Peripherals {
    pub fn new(mac: [u8; 6], psram_cap: u32) -> Self {
        Peripherals {
            fabric: Fabric::new(CPU_HZ, (97, 4)), i2s_clocks: Clocks::new(5, CPU_HZ), pcnt: Pcnt::new(4, 3).with_conf3(),
            adc: esp_periph::sar_adc::SarAdc::new_c5(CPU_HZ), rmt: esp32c6::periph::RmtC6::new(CPU_HZ),
            uart: [Uart::new(UartLayout::C6), Uart::new(UartLayout::C6)], usb: UsbSerialJtag::new(CPU_HZ).with_line_registers(), systimer: Systimer::new(),
            timg: [timer_group(), timer_group()], gpio: GpioC5::new(), io_mux: IoMuxC5(RegRam::new()), i2c: esp_periph::i2c::I2c::new().with_bus_time(40_000_000),
            efuse: EfuseC5::new(mac, psram_cap),
            spi0: SpiMemC5(SpiMem::new(false)),
            spi1: SpiMemC5(SpiMem::new(true)),
            gdma: AhbDma::new(), spi2: GpSpi::new(), sha: Sha::new(), ledc: Ledc::new(LedcLayout::C5), mcpwm: Mcpwm::new(80, 9), i2s: { let mut i = I2s::moved(CPU_HZ, 0x44, None, true); i.xtal_hz = 48_000_000; i }, sdio: esp_periph::sdio_slave::SdioSlave::new(esp_periph::sdio_slave::link()), modem: crate::modem::Modem::new(), ble: esp32c6::ble_bb::BleBb::new(CPU_HZ / 15 / 1_000_000), modem_lp_timer: crate::bt::ModemLpTimer::new(CPU_HZ / 15 / 100_000, esp32c6::modem_lp_timer::ARM_C5), ble_sec: esp32c6::ble_sec::BleSec::new(), wifi_mac: esp32c6::wifi::WifiMac::new(), wifi_time: MacTimeBlock::new(&esp_periph::mac_time::C5, CPU_HZ), aes: Aes::new(), rsa: Rsa::new(), ecc: esp_periph::ecc::Ecc::new(esp_periph::ecc::ECC_C5),
            intmtx: IntMatrix::new(), intpri: IntPri::new(), clic: Clic::new(3), cache: Cache::new(), lpsys: LpSysC5(LpSys::new()), pmu: esp_periph::pmu::Pmu::new(esp_periph::pmu::PMU_C5), pau: esp_periph::regdma::Pau::new(esp_periph::regdma::PAU_C5), pmu_events: 0, pcr: Pcr::new(),
            ana_mst: AnaMst::new(), i2c_ana_mst: esp32c6::periph::AnaMst::new(), assist_debug: AssistDebug::new(), rng: Rng::new(), clint: Clint::new(),
            misc: Misc::new(), spi_exec: false, clock: Self::new_clock(), last_status: [0; 4],
        }
    }

    pub fn block_name(block: u32) -> &'static str {
        match block {
            0x00 => "UART0", 0x01 => "UART1", 0x02 => "SPIMEM0", 0x03 => "SPIMEM1", 0x04 => "I2C", 0x05 => "UHCI",
            0x06 => "RMT", 0x07 => "LEDC", 0x08 => "TIMG0", 0x09 => "TIMG1", 0x0a => "SYSTIMER", 0x0b => "TWAI0",
            0x0c => "I2S", 0x0d => "TWAI1", 0x0e => "APB_SARADC", 0x0f => "USB_SERIAL_JTAG", 0x10 => "INTMTX",
            0x12 => "PCNT", 0x13 => "SOC_ETM", 0x14 => "MCPWM", 0x15 => "PARL_IO", 0x16 => "HINF", 0x17 => "SLC",
            0x18 => "SLCHOST", 0x19 => "PVT_MONITOR", 0x1a => "PSRAM_MEM_MONITOR", 0x80 => "AHB_DMA", 0x81 => "SPI2",
            0x82 => "BITSCRAMBLER", 0x87 => "KEYMNG", 0x88 => "AES", 0x89 => "SHA", 0x8a => "RSA", 0x8b => "ECC_MULT",
            0x8c => "DS", 0x8d => "HMAC", 0x8e => "ECDSA", 0x90 => "IO_MUX", 0x91 => "GPIO/GPIO_EXT", 0x92 => "MEM_MONITOR",
            0x93 => "PAU", 0x95 => "HP_SYSTEM", 0x96 => "PCR", 0x98 => "TEE", 0x99 => "HP_APM", 0x9a => "CPU_APM",
            0x9f => "MISC", 0xa0..=0xab => "MODEM0", 0xac => "MODEM1", 0xad => "MODEM_PWR0", 0xaf => "MODEM_PWR1",
            0xb0 => "PMU/LP_CLKRST/LP_TIMER", 0xb1 => "LP_AON/LP_UART/LP_I2C/LP_WDT", 0xb2 => "LP_I2C_ANA_MST/LPPERI/LP_ANA",
            0xb3 => "HUK/LP_TEE/LP_APM", 0xb4 => "LP_IO_MUX/LP_GPIO/EFUSE/OTP_DEBUG", 0xc0 => "TRACE", 0xc2 => "BUS_MONITOR",
            0xc5 => "INTPRI", 0xc8 => "CACHE",
            _ => "?",
        }
    }

    /// A register write that may change where the signals go, or a level.
    fn signals_written(&mut self, addr: u32, v: u32) {
        let addr = addr.wrapping_sub(PERIPH_BASE);
        let off = addr & 0xfff;
        match addr >> 12 {
            0x91 => if off >= 0xd4 {
                self.fabric.dirty = true;
                self.uart_pads().route();
            }
            0x90 => if let Some(pin) = off.checked_sub(0x0).map(|o| o / 4).filter(|&n| n < 29) {
                self.gpio.0.set_pad(pin as u8, v);
                self.gpio.0.set_input_enable(pin as u8, v & 1 << 9 != 0);              // FUN_IE
            }
            0x06 | 0x12 | 0x14 => self.fabric.dirty = true,
            0x96 => { self.fabric.dirty = true; self.i2s_clocked(); self.uart_clocks(); }
            0x00 | 0x01 if off == 0x20 => self.fabric.dirty = true,          // CONF0.AUTOBAUD_EN
            0x0c => self.i2s_clocked(),
            0x07 => {}
            _ => return,
        }
        self.settle_signals();
    }
    /// The clocks the I2S units put out now. MCLK is not modelled.
    fn i2s_clocked(&mut self) {
        for (unit, tx, bck, ws) in [(&self.i2s, true, 13, 14), (&self.i2s, false, 16, 17)] {
            let hz = unit.side(tx).clocks_hz(if tx { unit.tx_running() } else { unit.rx_running() });
            self.i2s_clocks.set_hz(bck - 13, hz.0);
            self.i2s_clocks.set_hz(ws - 13, hz.1);
        }
    }
    /// The UARTs' source clocks.
    fn uart_clocks(&mut self) {
        for n in 0..2 {
            let hz = Uart::sclk_hz(self.pcr.read(4 + 12 * n as u32), [48_000_000, 17_500_000, 80_000_000, 0]);
            self.uart[n].set_source(hz, CPU_HZ, 15);
        }
    }
    /// The UARTs as the pads connect them.
    fn uart_pads(&mut self) -> UartPads<'_, 2> {
        let [uart0, uart1] = &mut self.uart;
        UartPads { uarts: [uart0, uart1], gpio: &self.gpio.0, signals: [6, 9] }
    }
    /// Let the signals between the peripherals and the pads follow what happened up to now.
    #[inline]
    fn settle_signals(&mut self) {
        if self.fabric.watched() { self.settle_fabric(); } else { self.gpio.0.input_changes.clear(); }
    }
    /// The pads as a read finds them: signals nobody follows are only brought up to date here.
    #[inline]
    fn show_signals(&mut self) { if self.fabric.active() && !self.fabric.watched() { self.settle_fabric(); } }
    #[inline(never)]
    fn settle_fabric(&mut self) {
        let Peripherals { fabric, gpio: GpioC5(gpio), ledc, i2s_clocks, rmt, mcpwm, pcnt, uart: [uart0, uart1], clock, .. } = self;
        // (`soc/gpio_sig_map.h`)
        fabric.settle(gpio, &mut [
            Part { outputs: (0, 6), inputs: &[], device: ledc },
            Part { outputs: (64, 2), inputs: &[(64, 2, 0)], device: &mut rmt.rmt },
            Part { outputs: (80, 6), inputs: &[(80, 9, 0)], device: mcpwm },
            Part { outputs: (13, 5), inputs: &[], device: i2s_clocks },
            Part { outputs: (0, 0), inputs: &[(101, 16, 0), (76, 4, 32)], device: pcnt },
            Part { outputs: (6, 1), inputs: &[(6, 1, 0)], device: uart0 },
            Part { outputs: (9, 1), inputs: &[(9, 1, 0)], device: uart1 },
        ], clock.cycles());
        self.refresh_optional(0x14);
    }

    pub fn read32(&mut self, addr: u32) -> u32 { mmio::read32(self, addr) }
    pub fn write32(&mut self, addr: u32, v: u32) {
        self.write_register(addr, v);
        self.signals_written(addr, v);
    }

    fn write_register(&mut self, addr: u32, v: u32) {
        // I2C0 CTR.CONF_UPGATE (0x60004004 bit 5): the controller drives the pins the matrix gives
        // I2CEXT0_SDA (signal 47) and SCL (46) (`include/soc/gpio_sig_map.h`)
        if addr == 0x6000_4004 && v & (1 << 5) != 0 && self.i2c.has_pinned_devices() {
            let routes = crate::bus::PINS.routes(&self.gpio.0, &self.io_mux.0);
            self.i2c.set_pins(routes.i2c_pin(47).zip(routes.i2c_pin(46)));
        }
        // PCR_LEDC_CONF (0x48): RST_EN bit 1 resets the block
        if addr == PERIPH_BASE + 0x96048 && v & 2 != 0 { self.ledc = Ledc::new(LedcLayout::C5); }
        // PCR_PWM_CONF (0xa4): RST_EN bit 1 resets the MCPWM
        if addr == PERIPH_BASE + 0x960a4 && v & 2 != 0 { self.mcpwm = Mcpwm::new(80, 9); }
        if mmio::write32(self, addr, v).contains(WriteEffect::SPI_EXEC) { self.spi_exec = true; }
        // PCR_TIMERGROUPn_{TIMER,WDT}_CLK_CONF (0x58, 0x5c; 0x64, 0x68): SEL [21:20], EN [22]; the
        // sources in the order of `pcr_reg.h` and `timer_ll_set_clock_source`
        if let Some(n) = match addr.wrapping_sub(PERIPH_BASE + 0x96000) { 0x58 | 0x5c => Some(0), 0x64 | 0x68 => Some(1), _ => None } {
            let hz = |c: u32| if c & (1 << 22) == 0 { 0 } else { match (c >> 20) & 3 { 0 => 48_000_000, 1 => 17_500_000, 2 => 80_000_000, _ => 0 } };
            self.timg[n].set_timer_clock(0, hz(self.pcr.read(0x58 + 0xc * n as u32)));
            self.timg[n].set_wdt_clock(hz(self.pcr.read(0x5c + 0xc * n as u32)));
        }
        // PCR_CTRL_32K_CONF: 32K_SEL [2:0] picks what RTCCALICFG measures (3 RC_SLOW, 4 RC_FAST
        // divided by FOSC_TICK_NUM [15:8] + 1; the external 32 kHz clocks are on no board)
        if addr == PERIPH_BASE + 0x96000 + Pcr::CTRL_32K {
            let hz = match v & 7 { 3 => esp_periph::RTC_SLOW_HZ, 4 => esp_periph::timg::RC_FAST_HZ / u64::from((v >> 8 & 0xff) + 1), _ => 0 };
            for g in &mut self.timg { g.cal_hz = [hz; 4]; }
        }
        // PCR_I2S_{TX,RX}_CLKM_CONF (0x78, 0x80): DIV_NUM [19:12], SEL [21:20], EN [22]; the
        // *_DIV_CONF (0x7c, 0x84) have the S3's x/y/z/yn1 layout. The model reads them in its
        // own CLKM_CONF layout (DIV_NUM [7:0], ACTIVE 26, SEL [28:27]) at 0x34/0x3c and 0x30/0x38.
        if let Some(o) = match addr.wrapping_sub(PERIPH_BASE + 0x96000) { 0x78 => Some(0x34), 0x7c => Some(0x3c), 0x80 => Some(0x30), 0x84 => Some(0x38), _ => None } {
            let w = if o == 0x34 || o == 0x30 { ((v >> 12) & 0xff) | ((v >> 22) & 1) << 26 | ((v >> 20) & 3) << 27 } else { v };
            Device::write(&mut self.i2s, o, w);
        }
        // PCR_RMT_SCLK_CONF: the C6's fields, the sources in the order of PCR_LEDC_SCLK_CONF
        // (`rmt_ll_set_group_clock_src`)
        if addr == PERIPH_BASE + 0x96040 && v & (1 << 22) != 0 {
            let source = match (v >> 20) & 3 { 0 => 48_000_000, 1 => 17_500_000, 2 => 80_000_000, _ => 0 };
            self.rmt.rmt.set_group_clock(source, (v >> 12) & 0xff, v & 0x3f, (v >> 6) & 0x3f);
        }
        if addr == PERIPH_BASE + 0x96048 || addr == PERIPH_BASE + 0x9604c {
            // PCR_LEDC_SCLK_CONF (0x4c): SCLK_SEL [21:20] 0 XTAL (48 MHz), 1 RC_FAST (17.5 MHz),
            // 2 PLL_F80M; SCLK_EN bit 22 (esp_hal_ledc esp32c5 `ledc_ll_set_slow_clk_sel`)
            let (conf, clock) = (self.pcr.read(0x48), self.pcr.read(0x4c));
            self.ledc.external_clock_hz = if conf & 3 != 1 || clock & (1 << 22) == 0 { 0 } else {
                match (clock >> 20) & 3 { 0 => 48_000_000, 1 => 17_500_000, 2 => 80_000_000, _ => 0 }
            };
            self.refresh_optional(0x07);
        }
        if addr == PERIPH_BASE + 0x960a4 || addr == PERIPH_BASE + 0x960a8 {
            // PCR_PWM_CONF (0xa4): CLK_EN bit 0, RST_EN 1; PCR_PWM_CLK_CONF (0xa8): DIV_NUM
            // [19:12], CLKM_SEL [21:20] 0 XTAL (48 MHz), 1 RC_FAST, 2 PLL_F160M, CLKM_EN 22
            // (esp_hal_mcpwm esp32c5 `mcpwm_ll_group_set_clock_source`)
            let (conf, clock) = (self.pcr.read(0xa4), self.pcr.read(0xa8));
            let source = match (clock >> 20) & 3 { 0 => 48_000_000, 1 => 17_500_000, 2 => 160_000_000, _ => 0 };
            self.mcpwm.source_hz = source / (((clock >> 12) & 0xff) + 1) as u64;
            self.mcpwm.capture_hz = self.mcpwm.source_hz;                 // `SOC_MCPWM_CAPTURE_CLK_FROM_GROUP`
            self.mcpwm.clock_enabled = conf & 3 == 1 && clock & (1 << 22) != 0 && source != 0;
            self.refresh_optional(0x14);
        }
    }

    /// Whether SPI1 samples the flash and the PSRAM outside their data eyes (`mspi_eye`), with the
    /// delays both controllers take from SPI0's registers (DIN_MODE 0x184 and DIN_NUM 0x188 for the
    /// flash, SPI_SMEM_DIN_MODE 0x194 and _NUM 0x198 for the PSRAM) and SPI1's own extra dummy
    /// (TIMING_CALI 0x180, bits 4..2). Only at the clock with a known eye: an 80 MHz core (480 MHz
    /// over MSPI_FAST_DIV_NUM + 1, PCR 0x1c, `mspi_timing_ll_set_core_clock`), not divided.
    pub fn sampling_missed(&self) -> [bool; 2] {
        let (spi0, spi1) = (&self.spi0.0.regs, &self.spi1.0.regs);
        if self.pcr.read(0x1c) & 0xff != 5 || spi1.read(0x14) & (1 << 31) == 0 { return [false; 2]; }
        let extra = (spi1.read(0x180) >> 2 & 7) as i32;
        [(0x184, 0x188), (0x194, 0x198)].map(|(mode, num)| esp_periph::mspi_eye::C5_80M_STR.misses((spi0.read(mode) & 7) as u8, (spi0.read(num) & 3) as u8, extra))
    }

    /// The PWM signal on `pin`: an LEDC channel the matrix routes there (signals 0..5,
    /// `LEDC_LS_SIG_OUT0_IDX`; out_sel is 9 bits on the C5, so plain GPIO 256 is not one) or an
    /// MCPWM generator's (80..85).
    pub fn pwm_output(&self, pin: u8) -> Option<(f64, u32)> {
        let sel = *self.gpio.0.func_out_sel.get(pin as usize)?;
        if sel & 0x1ff >= 6 { return self.mcpwm.output(&self.gpio.0, pin); }
        self.ledc.output(&self.gpio.0, pin)
    }

    /// The CPU-subsystem windows: the CLIC and the CLINT.
    pub fn cpu_sub_read(&mut self, addr: u32) -> u32 {
        if (CLIC_BASE..CLIC_END).contains(&addr) { self.clic.read(addr - CLIC_BASE) } else { self.clint.read(addr - CLINT_BASE) }
    }
    pub fn cpu_sub_write(&mut self, addr: u32, v: u32) {
        if (CLIC_BASE..CLIC_END).contains(&addr) { self.clic.write(addr - CLIC_BASE, v) } else { self.clint.write(addr - CLINT_BASE, v) }
    }

    pub fn tick(&mut self, cycles: u64) {
        if self.pmu.busy() { return self.sleep_tick(cycles); }
        Dispatch::tick(self, cycles);
        self.take_wdt_resets();
        self.uart_pads().deliver();
        self.i2s_clocks.tick(cycles);
        if self.fabric.watched() || !self.gpio.0.input_changes.is_empty() { self.settle_signals(); }
    }
    /// Time while the chip sleeps: the crystal and the PLL are off, only the LP domain counts, and
    /// a source that is active ends it (`esp_periph::pmu`).
    #[inline(never)]
    fn sleep_tick(&mut self, cycles: u64) {
        let mut slow = 0;
        self.clock.advance(&Self::CLOCKS, cycles, |d, t| if d == ClockDomain::RtcSlow { slow = t });
        self.lpsys.0.tick_slow(slow, true);
        let l = self.pmu.layout;
        let mut active = std::mem::take(&mut self.pmu_events);
        if self.lpsys.0.alarms.fired() { active |= l.lp_timer; }
        if esp_periph::pmu::gpio_wakes(&self.gpio.0) { active |= l.gpio; }
        if self.pmu.enabled() & l.ext1 != 0 && self.lpsys.0.ext1_wakes(&self.gpio.0) { active |= l.ext1; }
        if Dispatch::source_status(self)[0] & 1 << src::WIFI_MAC != 0 { active |= l.wifi; }
        if self.pmu.step(active) && !self.lpsys.0.sw_reset { self.lpsys.0.sw_reset = true; self.lpsys.0.reset_cause = esp_periph::pmu::RST_DEEPSLEEP; }
    }
    /// Something arrived at UART `n`: its edges wake a sleeping chip.
    pub fn uart_wakes(&mut self, n: usize) { if self.pmu.busy() && n < 2 { self.pmu_events |= self.pmu.layout.uart[n]; } }
    /// A timer group's watchdog that reset the chip: the reset the SoC takes next.
    fn take_wdt_resets(&mut self) {
        for g in 0..2 {
            if let Some(system) = self.timg[g].wdt_reset.take() {
                if !self.lpsys.0.sw_reset { self.lpsys.0.sw_reset = true; self.lpsys.0.reset_cause = esp_periph::mwdt::reset_cause(g, system); }
            }
        }
    }
    pub fn cycles_until_timer(&self) -> u32 {
        let clocks = self.i2s_clocks.until_ps().map_or(u32::MAX, |ps| (ps as u128 * CPU_HZ as u128 / 1_000_000_000_000).clamp(1, u32::MAX as u128) as u32);
        Dispatch::cycles_until_deadline(self).min(clocks)
    }

    /// Re-derive the CLIC's external lines from the sources; true if the hart's input may differ.
    pub fn refresh_lines(&mut self) -> bool {
        let st = Dispatch::source_status(self);
        self.intmtx.status = st;
        let before = self.clic.pending();
        self.clic.set_lines(self.clint.lines(self.intmtx.lines(&st)));
        let changed = st != self.last_status || before != self.clic.pending();
        self.last_status = st;
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clic_presents_the_highest_level_enabled_pending_line() {
        let mut c = Clic::new(3);
        // line 17: enabled, level-triggered, priority 1 (ctl 0x20), vectored
        c.write(0x1000 + 17 * 4, 1 << 8 | 1 << 16 | 0x20 << 24);
        // line 20: enabled, priority 3 (ctl 0x60)
        c.write(0x1000 + 20 * 4, 1 << 8 | 0x60 << 24);
        assert_eq!(c.pending(), None);
        c.set_lines(1 << 17);
        assert_eq!(c.pending(), Some(riscv_rv32::state::clic_irq(17, 0x3f, true)));
        c.set_lines(1 << 17 | 1 << 20);
        assert_eq!(c.pending(), Some(riscv_rv32::state::clic_irq(20, 0x7f, false)));
        // level-triggered: IP follows the line
        c.set_lines(0);
        assert_eq!(c.pending(), None);
        assert_eq!(c.read(0x1000 + 17 * 4) & 1, 0);
        // unimplemented CTL bits read as ones
        assert_eq!(c.read(0x1000 + 17 * 4) >> 24, 0x3f);
    }

    /// IN_LINK RESTART goes on where the channel stopped (`gdma_append`), START from the
    /// address register; with no descriptor left RESTART takes the address register too.
    #[test]
    fn ahb_dma_restart_goes_on_from_where_the_channel_stopped() {
        let mut d = AhbDma::new();
        d.write(0x3ac, 0x4080_0100);                    // IN_LINK_ADDR_CH0
        d.write(0x70 + 0x10, 1 << 2);                   // IN_LINK_CH0: START
        assert_eq!(d.inner.gdma.inp[0].desc, 0x4080_0100);
        d.inner.gdma.inp[0].desc = 0x4080_0140;         // the channel moved on and parked
        d.inner.gdma.inp[0].running = false;
        d.write(0x70 + 0x10, 1 << 3);                   // RESTART
        assert_eq!((d.inner.gdma.inp[0].desc, d.inner.gdma.inp[0].running), (0x4080_0140, true));
        d.inner.gdma.inp[0].desc = 0;
        d.write(0x70 + 0x10, 1 << 3);
        assert_eq!(d.inner.gdma.inp[0].desc, 0x4080_0100);
        d.inner.gdma.inp[0].desc = 0x4080_0140;
        d.write(0x70 + 0x10, 1 << 2);
        assert_eq!(d.inner.gdma.inp[0].desc, 0x4080_0100, "START always loads the address");
    }

    #[test]
    fn clic_edge_lines_latch_until_software_clears_them() {
        let mut c = Clic::new(3);
        c.write(0x1000 + 18 * 4, 1 << 8 | 1 << 17 | 0x20 << 24);     // rising edge
        c.set_lines(1 << 18);
        c.set_lines(0);
        assert!(c.pending().is_some());
        c.write(0x1000 + 18 * 4, 1 << 8 | 1 << 17 | 0x20 << 24);     // IP = 0
        assert_eq!(c.pending(), None);
    }

    #[test]
    fn the_matrix_routes_sources_to_clic_lines() {
        let mut p = Peripherals::new([0; 6], 0);
        p.write32(PERIPH_BASE + 0x10000 + 4 * src::FROM_CPU0 as u32, 16 + 9);      // FROM_CPU_0 -> CPU interrupt 9
        p.cpu_sub_write(CLIC_BASE + 0x1000 + 25 * 4, 1 << 8 | 1 << 16 | 0x20 << 24);
        p.write32(PERIPH_BASE + 0xc5090, 1);                                       // INTPRI_CPU_INTR_FROM_CPU_0
        assert!(p.refresh_lines());
        assert_eq!(p.clic.pending().map(|i| i & 0xfff), Some(25));
        p.write32(PERIPH_BASE + 0xc5090, 0);
        p.refresh_lines();
        assert_eq!(p.clic.pending(), None);
    }
}
