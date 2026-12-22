//! RTC IO: the pads the RTC domain can take from the digital GPIOs (`rtc_io_reg.h` of the ESP32 and
//! the ESP32-S3), with their output, enable and input registers, and their hold bits. A pad belongs
//! to the RTC domain while MUX_SEL of its own register is set.
use crate::{gpio::PadDrive, Gpio, RegRam};

/// A pad: its GPIO, the offset of its register in the block, and there the bits MUX_SEL and
/// FUN_IE, the pull-up, pull-down and hold (32: it has none).
pub struct RtcPad { pub gpio: u8, pub reg: u16, pub mux: u8, pub ie: u8, pub up: u8, pub down: u8, pub hold: u8 }

/// The ESP32's 18 pads by RTC number (`rtc_io_desc`, ESP-IDF v5.5 soc/esp32/rtc_io_periph.c).
pub const ESP32: [RtcPad; 18] = {
    const fn pad(gpio: u8, reg: u16, mux: u8, ie: u8, up: u8, down: u8, hold: u8) -> RtcPad { RtcPad { gpio, reg, mux, ie, up, down, hold } }
    const fn touch(gpio: u8, n: u16) -> RtcPad { pad(gpio, 0x94 + 4 * n, 19, 13, 27, 28, 31) }
    [pad(36, 0x7c, 27, 19, 32, 32, 31), pad(37, 0x7c, 26, 14, 32, 32, 30), pad(38, 0x7c, 25, 9, 32, 32, 29), pad(39, 0x7c, 24, 4, 32, 32, 28),
     pad(34, 0x80, 29, 23, 32, 32, 31), pad(35, 0x80, 28, 18, 32, 32, 30), pad(25, 0x84, 17, 11, 27, 28, 29), pad(26, 0x88, 17, 11, 27, 28, 29),
     pad(33, 0x8c, 18, 11, 27, 28, 29), pad(32, 0x8c, 17, 5, 22, 23, 24),
     touch(4, 0), touch(0, 1), touch(2, 2), touch(15, 3), touch(13, 4), touch(12, 5), touch(14, 6), touch(27, 7)]
};
/// The S3's 22 pads, GPIO 0..21 in order (soc/esp32s3/rtc_io_periph.c); their holds are in
/// RTC_CNTL_PAD_HOLD_REG.
pub const S3: [RtcPad; 22] = {
    const NONE: RtcPad = RtcPad { gpio: 0, reg: 0, mux: 19, ie: 13, up: 27, down: 28, hold: 32 };
    let mut pads = [NONE; 22];
    let mut n = 0;
    while n < 22 { pads[n] = RtcPad { gpio: n as u8, reg: 0x84 + 4 * n as u16, ..NONE }; n += 1; }
    pads
};

#[derive(emu_snap::Snap)]
pub struct RtcIo {
    #[snap(skip)]
    pads: &'static [RtcPad],
    /// the bit of RTC pad 0 in OUT, ENABLE, STATUS and IN: 14 on the ESP32, 10 on the S3
    first: u32,
    out: u32, enable: u32, status: u32,
}
impl RtcIo {
    pub fn new(pads: &'static [RtcPad]) -> Self { RtcIo { pads, first: 32 - pads.len() as u32, out: 0, enable: 0, status: 0 } }
    pub fn pads(&self) -> &'static [RtcPad] { self.pads }
    /// OUT, ENABLE and STATUS; their set and clear registers read 0.
    pub fn read_own(&self, off: u32) -> u32 { match off { 0x00 => self.out, 0x0c => self.enable, 0x18 => self.status, _ => 0 } }
    pub fn write(&mut self, off: u32, v: u32) -> bool {
        let v = v & !((1 << self.first) - 1);
        match off {
            0x00 => self.out = v, 0x04 => self.out |= v, 0x08 => self.out &= !v,
            0x0c => self.enable = v, 0x10 => self.enable |= v, 0x14 => self.enable &= !v,
            0x18 => self.status = v, 0x1c => self.status |= v, 0x20 => self.status &= !v,
            0x24 => {}
            _ => return false,
        }
        true
    }
    /// Give `gpio` the pads as the registers have them: `ram` holds the block's other registers at
    /// `base`.
    pub fn apply(&self, ram: &RegRam, base: u32, gpio: &mut Gpio) {
        let (mut pads, mut d) = (0u64, PadDrive::default());
        for (n, p) in self.pads.iter().enumerate() {
            let conf = ram.read(base + p.reg as u32);
            let on = |bit: u8| bit < 32 && conf & 1 << bit != 0;
            if !on(p.mux) { continue; }
            let (pad, bit) = (1u64 << p.gpio, 1 << (n as u32 + self.first));
            pads |= pad;
            let high = self.out & bit != 0;
            let open_drain = ram.read(base + 0x28 + 4 * n as u32) & (1 << 2) != 0;            // RTC_GPIO_PINn PAD_DRIVER
            if high { d.out |= pad; }
            if self.enable & bit != 0 && !(open_drain && high) { d.driving |= pad; }
            if on(p.up) { d.up |= pad; }
            if on(p.down) { d.down |= pad; }
            if on(p.ie) { d.input |= pad; }
        }
        gpio.set_rtc_pads(pads, d);
    }
    /// The pads (a bit an RTC number) as levels, for the wake-up sources that watch them.
    pub fn levels(&self, gpio: &Gpio) -> u32 { self.pads.iter().enumerate().fold(0, |v, (n, p)| v | u32::from(gpio.level(p.gpio)) << n) }
}
