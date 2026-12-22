//! Light and deep sleep of the ESP32, ESP32-S3 and ESP32-C3 (RTC_CNTL): SLEEP_EN stops the CPUs and every
//! clock but the RTC domain's until an enabled wake-up source is up. Light sleep then goes on where
//! it was with SLP_WAKEUP raised (ESP-IDF's `rtc_sleep_start` polls for it); deep sleep
//! (DG_WRAP_PD_EN) ends in a reset with cause DEEPSLEEP.
//!
//! Sources: EXT0, EXT1, GPIO (light sleep), the RTC timer, UART0 and 1 (light sleep). Not
//! modelled: SDIO, Wi-Fi, touch, ULP and Bluetooth wake-ups. The time the chip takes to fall
//! asleep and to wake is not counted, nor does the RTC watchdog count while it sleeps
//! (WDT_PAUSE_IN_SLP, which ESP-IDF sets).
use crate::{Gpio, RegRam};

pub const EXT0: u32 = 1 << 0;
pub const EXT1: u32 = 1 << 1;
pub const GPIO: u32 = 1 << 2;
pub const TIMER: u32 = 1 << 3;
pub const UART0: u32 = 1 << 6;
/// SLP_WAKEUP and SLP_REJECT of RTC_CNTL_INT_RAW
pub const INT_WAKEUP: u32 = 1 << 0;
pub const INT_REJECT: u32 = 1 << 1;

/// Where a chip's RTC_CNTL has what sleep needs (`rtc_cntl_reg.h`).
pub struct Layout {
    pub wakeup_state: u32, pub ena_shift: u32,
    /// the register the wake-up cause appears in
    pub cause: u32,
    pub ext_conf: u32, pub ext1: u32, pub ext1_status: u32, pub dig_pwc: u32,
    /// RTC_IO_EXT_WAKEUP0_REG: the RTC pad EXT0 watches, from bit 27
    pub ext0_sel: u32,
    /// SLP_REJECT_CONF, its REJECT_ENA shift and LIGHT_SLP_REJECT_EN bit, SLP_REJECT_CAUSE
    pub reject: Option<(u32, u32, u32, u32)>,
    /// the timer wakes the chip only with SLP_TIMER1's MAIN_TIMER_ALARM_EN (16) set; ESP-IDF never
    /// sets it on the ESP32 and sleeps by the timer all the same
    pub alarm_enable: bool,
    /// the C3 has no EXT0 and EXT1; pads 0..5 wake it from deep sleep as RTC_CNTL_GPIO_WAKEUP says
    pub gpio_wakeup: Option<u32>,
}
pub const ESP32: Layout = Layout { wakeup_state: 0x38, ena_shift: 11, cause: 0x38, ext_conf: 0x60, ext1: 0xcc, ext1_status: 0xd0, dig_pwc: 0x84, ext0_sel: 0x4bc, reject: None, alarm_enable: false, gpio_wakeup: None };
pub const S3: Layout = Layout { wakeup_state: 0x3c, ena_shift: 15, cause: 0x130, ext_conf: 0x64, ext1: 0xe0, ext1_status: 0xe4, dig_pwc: 0x90, ext0_sel: 0x4dc, reject: Some((0x68, 12, 30, 0x128)), alarm_enable: true, gpio_wakeup: None };
pub const C3: Layout = Layout { wakeup_state: 0x3c, ena_shift: 15, cause: 0xf8, ext_conf: 0, ext1: 0, ext1_status: 0, dig_pwc: 0x88, ext0_sel: 0, reject: Some((0x68, 12, 30, 0xf0)), alarm_enable: true, gpio_wakeup: Some(0x110) };

#[derive(Default, emu_snap::Snap)]
pub struct Sleep {
    /// the CPUs and the digital clocks stand still
    pub asleep: bool,
    deep: bool,
    /// something came in on UART0 (bit 0) or UART1 (bit 1) while asleep
    pub uart_input: u32,
}
/// What `Sleep::check` found.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Woke { Light, Deep }

impl Sleep {
    /// SLEEP_EN was written. Returns the raw interrupt bits it raises at once.
    pub fn enter(&mut self, l: &Layout, ram: &mut RegRam, slow_ticks: u64, rtc_pads: u32, gpio: &Gpio) -> u32 {
        self.deep = ram.read(l.dig_pwc) & (1 << 31) != 0;                       // DG_WRAP_PD_EN
        self.uart_input = 0;
        if let (Some((conf, shift, enable, cause)), false) = (l.reject, self.deep) {
            let active = self.active(l, ram, slow_ticks, rtc_pads, gpio) & ram.read(conf) >> shift & !TIMER;
            if active != 0 && ram.read(conf) & 1 << enable != 0 { ram.write(cause, active); return INT_REJECT; }
        }
        self.asleep = true;
        0
    }
    fn enabled(l: &Layout, ram: &RegRam) -> u32 { ram.read(l.wakeup_state) >> l.ena_shift }
    /// The slow-clock tick the timer wakes the chip at, when it is armed.
    fn alarm(l: &Layout, ram: &RegRam) -> Option<u64> {
        let high = ram.read(0x08);
        (high & 1 << 16 != 0 || !l.alarm_enable).then(|| u64::from(high & 0xffff) << 32 | u64::from(ram.read(0x04)))
    }
    fn active(&self, l: &Layout, ram: &RegRam, slow_ticks: u64, rtc_pads: u32, gpio: &Gpio) -> u32 {
        let mut up = 0;
        if let Some(at) = l.gpio_wakeup { return self.active_c3(ram.read(at), l, ram, slow_ticks, gpio); }
        let conf = ram.read(l.ext_conf);
        if (rtc_pads >> (ram.read(l.ext0_sel) >> 27) & 1 != 0) == (conf & 1 << 30 != 0) { up |= EXT0; }
        let sel = ram.read(l.ext1) & 0x3f_ffff & if l.ext1 == ESP32.ext1 { 0x3_ffff } else { 0x3f_ffff };
        // EXT_WAKEUP1_LV: any selected pad high, or all of them low (any low on the S3)
        let any_low = l.ext1 != ESP32.ext1;
        if sel != 0 && (if conf & 1 << 31 != 0 { rtc_pads & sel != 0 } else if any_low { !rtc_pads & sel != 0 } else { rtc_pads & sel == 0 }) { up |= EXT1; }
        if Self::gpio_up(gpio) { up |= GPIO; }
        if Self::alarm(l, ram).is_some_and(|t| t <= slow_ticks) { up |= TIMER; }
        up | self.uart_input * UART0
    }
    /// A pad with WAKEUP_ENABLE is at the level its interrupt type asks for.
    fn gpio_up(gpio: &Gpio) -> bool {
        (0..gpio.pins()).any(|p| { let c = gpio.pin_config(p); c & 1 << 10 != 0 && matches!((c >> 7 & 7, gpio.level(p)), (4, false) | (5, true)) })
    }
    /// The pads of RTC_CNTL_GPIO_WAKEUP `conf` (enable bit 31 - n, type from bit 23 - 3n) at their level.
    fn wakeup_pads(conf: u32, gpio: &Gpio) -> u32 {
        (0..6).filter(|&n| conf & 1 << (31 - n) != 0 && matches!((conf >> (23 - 3 * n) & 7, gpio.level(n as u8)), (4, false) | (5, true))).fold(0, |m, n| m | 1 << n)
    }
    fn active_c3(&self, conf: u32, l: &Layout, ram: &RegRam, slow_ticks: u64, gpio: &Gpio) -> u32 {
        let pads = if self.deep { Self::wakeup_pads(conf, gpio) != 0 } else { Self::gpio_up(gpio) };
        let timer = Self::alarm(l, ram).is_some_and(|t| t <= slow_ticks);
        u32::from(pads) * GPIO | u32::from(timer) * TIMER | self.uart_input * UART0
    }
    /// The sources up now that may end this sleep.
    fn wakes(&self, l: &Layout, ram: &RegRam, slow_ticks: u64, rtc_pads: u32, gpio: &Gpio) -> u32 {
        let deep_only = match (self.deep, l.gpio_wakeup) { (false, _) => u32::MAX, (true, None) => !(GPIO | 3 * UART0), (true, Some(_)) => !(3 * UART0) };
        self.active(l, ram, slow_ticks, rtc_pads, gpio) & Self::enabled(l, ram) & deep_only
    }
    /// Wake when an enabled source is up: its cause goes into the registers.
    pub fn check(&mut self, l: &Layout, ram: &mut RegRam, slow_ticks: u64, rtc_pads: u32, gpio: &Gpio) -> Option<Woke> {
        if !self.asleep { return None; }
        let cause = self.wakes(l, ram, slow_ticks, rtc_pads, gpio);
        if cause == 0 { return None; }
        self.asleep = false;
        let keep = if l.cause == l.wakeup_state { ram.read(l.cause) & !((1 << l.ena_shift) - 1) } else { 0 };
        ram.write(l.cause, keep | cause);
        if let (Some(at), true) = (l.gpio_wakeup, self.deep && cause & GPIO != 0) {
            let conf = ram.read(at);
            ram.write(at, conf | Self::wakeup_pads(conf, gpio));
        }
        if cause & EXT1 != 0 {
            let sel = ram.read(l.ext1) & 0x3f_ffff;
            let high = ram.read(l.ext_conf) & 1 << 31 != 0;
            ram.write(l.ext1_status, sel & if high { rtc_pads } else { !rtc_pads });
        }
        Some(if self.deep { Woke::Deep } else { Woke::Light })
    }
    /// Slow-clock ticks until the timer wakes the chip; 0 when a source is up already, which `check`
    /// finds at once.
    pub fn ticks_until(&self, l: &Layout, ram: &RegRam, slow_ticks: u64, rtc_pads: u32, gpio: &Gpio) -> Option<u64> {
        if !self.asleep { return None; }
        if self.wakes(l, ram, slow_ticks, rtc_pads, gpio) != 0 { return Some(0); }
        if Self::enabled(l, ram) & TIMER == 0 { return None; }
        Self::alarm(l, ram).map(|t| t.saturating_sub(slow_ticks).max(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn light_sleep_ends_at_the_timer_and_deep_sleep_only_by_an_enabled_source() {
        let (mut ram, gpio, mut s) = (RegRam::new(), Gpio::new(), Sleep::default());
        ram.write(0x04, 500);
        ram.write(0x08, 1 << 16);
        ram.write(S3.wakeup_state, TIMER << 15);
        assert_eq!(s.enter(&S3, &mut ram, 100, 0, &gpio), 0);
        assert_eq!(s.ticks_until(&S3, &ram, 100, 0, &gpio), Some(400));
        assert_eq!(s.check(&S3, &mut ram, 499, 0, &gpio), None);
        assert_eq!(s.check(&S3, &mut ram, 500, 0, &gpio), Some(Woke::Light));
        assert_eq!((ram.read(S3.cause), s.asleep), (TIMER, false));
        // deep, waiting for RTC pad 3 to go low (EXT0)
        ram.write(S3.dig_pwc, 1 << 31);
        ram.write(S3.wakeup_state, EXT0 << 15);
        ram.write(S3.ext0_sel, 3 << 27);
        s.enter(&S3, &mut ram, 600, 1 << 3, &gpio);
        assert_eq!(s.ticks_until(&S3, &ram, 600, 1 << 3, &gpio), None);
        assert_eq!(s.ticks_until(&S3, &ram, 600, 0, &gpio), Some(0), "the pad is low already");
        assert_eq!(s.check(&S3, &mut ram, 10_000, 1 << 3, &gpio), None);
        assert_eq!(s.check(&S3, &mut ram, 10_000, 0, &gpio), Some(Woke::Deep));
    }
}
