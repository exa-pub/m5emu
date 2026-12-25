//! S3/C3/C6 default-eFuse voltage transfer curves and C3/C5/C6 APB SAR one-shot controller.
use crate::{AnalogInputs, Device, RegRam, WriteEffect};

#[derive(Clone, Copy, emu_snap::Snap)]
pub enum Calibration {
    S3Adc1,
    S3Adc2,
    C3,
    C6,
}

// ESP-IDF v5.5 components/esp_adc/{esp32s3,esp32c3,esp32c6}/curve_fitting_coefficients.c.
// Coefficients copyright 2019-2024 Espressif Systems (Shanghai) CO LTD.
// Converted to Rust triples; Apache-2.0, see ../LICENSE-ADC.
// S3 ADC1 retains IDF v4.4.7 esp_adc_cal arithmetic from PR #165.
const S3_ADC1: [[(u64, u64, i32); 5]; 4] = [
    [(27856531419538344, 10000000000000000, -1), (50871540569528, 10000000000000000, -1), (9798249589, 1000000000000000, 1), (0, 0, 0), (0, 0, 0)],
    [(29831022915028695, 10000000000000000, -1), (49393185868806, 10000000000000000, -1), (101379430548, 10000000000000000, 1), (0, 0, 0), (0, 0, 0)],
    [(23285545746296417, 10000000000000000, -1), (147640181047414, 10000000000000000, -1), (208385525314, 10000000000000000, 1), (0, 0, 0), (0, 0, 0)],
    [(644403418269478, 1000000000000000, -1), (644334888647536, 10000000000000000, -1), (1297891447611, 10000000000000000, 1), (70769718, 1000000000000000, -1), (13515, 1000000000000000, 1)],
];
const S3_ADC2: [[(u64, u64, i32); 5]; 4] = [
    [(25668651654328927, 10000000000000000, -1), (1353548869615, 10000000000000000, 1), (36615265189, 10000000000000000, 1), (0, 0, 0), (0, 0, 0)],
    [(23690184690298404, 10000000000000000, -1), (66319894226185, 10000000000000000, -1), (118964995959, 10000000000000000, 1), (0, 0, 0), (0, 0, 0)],
    [(9452499397020617, 10000000000000000, -1), (200996773954387, 10000000000000000, -1), (259011467956, 10000000000000000, 1), (0, 0, 0), (0, 0, 0)],
    [(12247719764336924, 10000000000000000, 1), (755717904943462, 10000000000000000, -1), (1478791187119, 10000000000000000, 1), (79672528, 1000000000000000, -1), (15038, 1000000000000000, 1)],
];
const C3: [[(u64, u64, i32); 5]; 4] = [
    [(225966470500043, 1000000000000000, -1), (7265418501948, 10000000000000000, -1), (109410402681, 10000000000000000, 1), (0, 0, 0), (0, 0, 0)],
    [(4229623392600516, 10000000000000000, 1), (731527490903, 10000000000000000, -1), (88166562521, 10000000000000000, 1), (0, 0, 0), (0, 0, 0)],
    [(1017859239236435, 1000000000000000, -1), (97159265299153, 10000000000000000, -1), (149794028038, 10000000000000000, 1), (0, 0, 0), (0, 0, 0)],
    [(14912262772850453, 10000000000000000, -1), (228549975564099, 10000000000000000, -1), (356391935717, 10000000000000000, 1), (179964582, 10000000000000000, -1), (42046, 10000000000000000, 1)],
];
const C6: [[(u64, u64, i32); 5]; 4] = [
    [(0, 0, 0), (0, 0, 0), (0, 0, 0), (0, 0, 0), (0, 0, 0)],
    [(0, 0, 0), (0, 0, 0), (0, 0, 0), (0, 0, 0), (0, 0, 0)],
    [(12217864764388775, 10000000000000000, -1), (1954123107752, 10000000000000000, -1), (6409679727, 10000000000000000, 1), (0, 0, 0), (0, 0, 0)],
    [(3915910437042445, 10000000000000000, -1), (31536470857564, 10000000000000000, -1), (12493873014, 10000000000000000, 1), (0, 0, 0), (0, 0, 0)],
];

/// Calibrated millivolts with default zero eFuse calibration differences.
/// S3 ADC1 uses IDF 4.4's uint32 product and 1,000,000 scale; the others use IDF 5.5's
/// 65,536 scale. C6 block version 0.3 selects V2; C3 and S3 select V1.
pub fn millivolts(raw: u32, atten: u32, calibration: Calibration) -> u32 {
    let a = (atten & 3) as usize;
    let (digi, mv, coefficients) = match calibration {
        Calibration::S3Adc1 => ([3200, 2400, 1700, 900][a], 850, &S3_ADC1[a]),
        Calibration::S3Adc2 => ([3240, 2410, 1720, 915][a], 850, &S3_ADC2[a]),
        Calibration::C3 => (2000, [400, 550, 750, 1370][a], &C3[a]),
        Calibration::C6 => (if a == 2 { 2900 } else { 2850 }, [750, 1000, 1500, 2800][a], &C6[a]),
    };
    let voltage = match calibration {
        Calibration::S3Adc1 => u64::from(raw.wrapping_mul(1_000_000 * mv / digi)) / 1_000_000,
        _ => u64::from(raw) * u64::from(65536 * mv / digi) / 65536,
    };
    if voltage == 0 { return 0; }
    let mut power = 1u64; let mut error = 0i32;
    for &(coefficient, divisor, sign) in coefficients {
        if divisor == 0 { break; }
        error = error.wrapping_add(((power.wrapping_mul(coefficient) / divisor) as i32).wrapping_mul(sign));
        power = power.wrapping_mul(voltage);
    }
    (voltage as i32).wrapping_sub(error) as u32
}

pub fn voltage_code(volts: f32, atten: u32, calibration: Calibration) -> u32 {
    let want = (volts.max(0.0) * 1000.0) as i64;
    (0..4096).min_by_key(|&raw| (i64::from(millivolts(raw, atten, calibration) as i32) - want).abs()).unwrap()
}

/// TSENS_OUT for a die at about 25 °C (see `read`).
const TSENS_25C: u32 = 104;

/// The temperature sensor as the P4 and the S31 have it, a block of its own (LP_TSENSOR):
/// TSENS_CTRL (0x0) carries TSENS_OUT [7:0] and TSENS_READY (bit 8), which ESP-IDF converts as the
/// other chips' (`hal/esp32p4/include/hal/temperature_sensor_ll.h` L36-38, L123). It measures while
/// TSENS_POWER_UP (bit 22) is set, a conversion being done at once; without power OUT and READY
/// read 0 (a guess). The alarm and its interrupt are not modelled.
#[derive(emu_snap::Snap)]
pub struct Tsens { ram: RegRam }
impl Default for Tsens { fn default() -> Self { let mut ram = RegRam::new(); ram.write(0, 0x0001_9400); Tsens { ram } } }
impl Device for Tsens {
    fn read(&mut self, off: u32) -> u32 {
        if off != 0 { return self.ram.fallback_read(off); }
        let ctrl = self.ram.read(0);
        ctrl | if ctrl & 1 << 22 != 0 { 1 << 8 | TSENS_25C } else { 0 }
    }
    fn write(&mut self, off: u32, value: u32) -> WriteEffect { if off == 0 { self.ram.write(0, value & 0x00ff_f600) } else { self.ram.fallback_write(off, value) } WriteEffect::NONE }
}

#[derive(emu_snap::Snap)]
pub struct SarAdc {
    pub analog: AnalogInputs,
    pub now_cycles: u64,
    c6: bool,
    /// the C5: the C6's register layout, ADC1 channel n on GPIO n + 1 (`soc/esp32c5/include/soc/
    /// adc_channel.h`); the analog inputs are numbered by GPIO
    c5: bool,
    ram: RegRam,
    raw: u32,
}
impl SarAdc {
    pub fn new(c6: bool, cpu_hz: u64) -> Self {
        Self { analog: AnalogInputs::new(cpu_hz).within_range(c6), now_cycles: 0, c6, c5: false, ram: RegRam::new(), raw: 0 }
    }
    /// The C5's controller. Its voltage curve is taken to be the C6's (a guess: the C5's
    /// curve-fitting coefficients are not in this model).
    pub fn new_c5(cpu_hz: u64) -> Self { Self { c5: true, ..Self::new(true, cpu_hz) } }
}
impl Device for SarAdc {
    fn read(&mut self, off: u32) -> u32 {
        match off {
            0x44 => self.raw,
            0x48 => self.raw & self.ram.read(0x40),
            0x4c => 0,
            // APB_TSENS_CTRL: TSENS_OUT [7:0] reads the code of about 25 °C: ESP-IDF converts it as
            // 0.4386 · out - 27.88 · offset - 20.52 (`temperature_sensor_ll.h`, C3 and C6 alike), so
            // 104 is 25.1 °C at the default range's offset 0 and stays inside the driver's -40..125
            // °C at any other (the die temperature itself is a guess)
            0x58 => (self.ram.read(off) & !0xff) | TSENS_25C,
            _ => self.ram.fallback_read(off),
        }
    }
    fn write(&mut self, off: u32, value: u32) -> WriteEffect {
        match off {
            0x20 => {
                let old = self.ram.read(off);
                self.ram.write(off, value);
                if value & !old & (1 << 29) != 0 {
                    // SARADC1_ONETIME_SAMPLE (31) and SARADC2_.. (30) say which unit samples. A
                    // channel without a pad converts too: the self-calibrations of ESP-IDF
                    // (`adc_hal_self_calibration`) and esp-hal read channel 15 of ADC1 with its
                    // input tied to ground inside, and wait for its end. It reads 0 V here,
                    // without the offset a real one has.
                    let channel = (value >> 25) & 15;
                    let unit = if value & 1 << 31 != 0 { Some(0) } else if value & 1 << 30 != 0 { Some(1) } else { None };
                    let pin = match (self.c6, channel) {
                        (true, 0..=5) if self.c5 => Some(channel as u8 + 1),
                        _ if self.c5 => None,
                        (true, 0..=6) | (false, 0..=4) => Some(channel as u8),
                        (false, 8) => Some(5),
                        _ => None,
                    };
                    if let Some(unit) = unit {
                        let calibration = if self.c6 { Calibration::C6 } else { Calibration::C3 };
                        let code = |v| voltage_code(v, (value >> 23) & 3, calibration);
                        let raw = match pin.filter(|_| channel >> 3 == unit) { Some(pin) => self.analog.convert(pin, self.now_cycles, code), None => code(0.0) };
                        self.ram.write(0x2c + 4 * unit, raw);
                        self.raw |= 1 << (31 - unit);
                    }
                }
            }
            0x4c => self.raw &= !value,
            0x2c | 0x30 | 0x44 | 0x48 => {}
            _ => self.ram.fallback_write(off, value),
        }
        WriteEffect::NONE
    }
}

#[cfg(test)]
mod calibration_tests {
    use super::*;
    /// The self-calibrations sample channel 15 of ADC1, which has no pad, and wait for its end.
    #[test]
    fn a_channel_without_a_pad_converts_for_the_unit_told_to() {
        for (c6, unit) in [(true, 0), (false, 0), (false, 1)] {
            let mut a = SarAdc::new(c6, 160_000_000);
            a.write(0x2c + 4 * unit, 0);
            a.write(0x20, 1 << (31 - unit) | 15 << 25 | 1 << 29);
            assert_eq!((a.read(0x44), a.read(0x2c + 4 * unit)), (1 << (31 - unit), 0), "c6 {c6} unit {unit}");
        }
    }
    #[test]
    fn idf44_forward_matches_hand_computed_points() {
        // atten3, digi 900: coeff_a = 944444; raw 1000 → v = 944 mV, error = -0 - 60 + 115 - 59 + 10 = 6 → 938
        assert_eq!(millivolts(1000, 3, Calibration::S3Adc1), 938);
        assert_eq!(millivolts(0, 3, Calibration::S3Adc1), 0);
        // All four attenuations against IDF v4.4.7's own C (esp_adc_cal/esp32s3/esp_adc_cal.c +
        // esp_adc_cal_common.c, compiled unchanged): (atten, raw) -> mV at raw 1000 and 3000.
        // The full 4 x 4096 table matched exactly when this was written.
        for (atten, raw, mv) in [(0, 1000, 268), (0, 3000, 796), (1, 1000, 356), (1, 3000, 1058),
                                 (2, 1000, 504), (2, 3000, 1478), (3, 1000, 938), (3, 3000, 2713)] {
            assert_eq!(millivolts(raw, atten, Calibration::S3Adc1), mv, "atten {atten} raw {raw}");
        }
    }
    #[test]
    fn injected_volts_round_trip_through_the_firmware_formula() {
        for mv in [200u32, 500, 1000, 1650, 2500, 3000] {
            let code = voltage_code(mv as f32 / 1000.0, 3, Calibration::S3Adc1);
            let back = millivolts(code, 3, Calibration::S3Adc1) as i64;
            assert!((back - mv as i64).abs() <= 1, "{mv} mV → code {code} → {back} mV");
        }
    }
    #[test]
    fn s3_adc1_preserves_all_12_bit_idf44_values() {
        // FNV-1a of little-endian u32 results from unchanged PR #165, raw 0..4096.
        for (atten, expected) in [0x8d1925107b2b6226, 0x4a688a8ccb028764, 0xdbd6af723f3116ad, 0x169fa60ebe565fba].into_iter().enumerate() {
            let mut hash = 0xcbf29ce484222325u64;
            for raw in 0..4096 {
                for byte in millivolts(raw, atten as u32, Calibration::S3Adc1).to_le_bytes() {
                    hash = (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3);
                }
            }
            assert_eq!(hash, expected, "atten {atten}");
        }
    }
}
