//! Where in a data beat SPI0/1 samples the flash and the PSRAM. At full speed a read only works
//! when the sampling point falls into the data's eye, and ESP-IDF finds that point at every boot: it
//! reads known data through SPI1 at each setting of a table ordered by sampling time (DIN_MODE,
//! DIN_NUM, extra dummy clocks), takes the longest run of good ones and warns "tuning fail, best
//! point is fallen back" when a run is too short or too long, as it is when every point reads
//! well ([mspi_timing_by_mspi_delay.c][1], tables in [mspi_timing_tuning_configs.h][2]).
//!
//! The tables have the same number of points in every clock, so a setting's place in its table is
//! its sampling point in equal steps of a clock, and an extra dummy clock moves it by one clock.
//! The eyes are those real chips print (each table cites them); which points at its edges still
//! work varies from board to board.
//!
//! [1]: https://github.com/espressif/esp-idf/blob/v5.5/components/esp_hw_support/mspi_timing_tuning/port/esp32s3/mspi_timing_by_mspi_delay.c#L424-L550
//! [2]: https://github.com/espressif/esp-idf/blob/v5.5/components/esp_hw_support/mspi_timing_tuning/port/esp32s3/mspi_timing_tuning_configs.h

/// The sampling points of one clock configuration.
pub struct Eye {
    /// points in one SPI clock
    pub steps: i32,
    /// (DIN_MODE, DIN_NUM) and the point it samples at with no extra dummy clock
    pub points: &'static [((u8, u8), i32)],
    /// the first good point and how many follow each other
    pub good: (i32, i32),
    /// the good points come again in every clock: the driver's test pattern reads the same
    pub repeats: bool,
}
impl Eye {
    /// Whether a read samples outside the eye. A setting the table does not have reads well.
    pub fn misses(&self, mode: u8, num: u8, extra_dummy: i32) -> bool {
        let Some(&(_, at)) = self.points.iter().find(|p| p.0 == (mode, num)) else { return false };
        let at = at + extra_dummy * self.steps - self.good.0;
        !(0..self.good.1).contains(&if self.repeats { at.rem_euclid(self.steps) } else { at })
    }
}

/// ESP32-S3 octal PSRAM, 80 MHz DTR from a 160 MHz core: `[0] good, [1] [2] bad, [3]..[6] good,
/// [7] [8] bad, [9]..[12] good, [13] bad` ([esp-idf #17488][1], [esp-iot-solution #468][2]
/// alike but for one edge); boards report index 4, 5 or 6 and no warning.
///
/// [1]: https://github.com/espressif/esp-idf/issues/17488
/// [2]: https://github.com/espressif/esp-iot-solution/issues/468
pub static S3_PSRAM_80M_DTR: Eye = Eye { steps: 6, points: &[((0, 0), 0), ((4, 2), -11), ((2, 1), -10), ((4, 1), -9), ((1, 0), -2), ((4, 0), -7)], good: (3, 4), repeats: true };
/// ESP32-S3 quad flash, 120 MHz STR from a 240 MHz core. A bit lasts a clock, four points; boards
/// report index 2 ([esp-webrtc-solution #25](https://github.com/espressif/esp-webrtc-solution/issues/25))
/// or 3 ([SenseCAP_Indicator #54](https://github.com/Seeed-Solution/SenseCAP_Indicator_ESP32/issues/54)).
pub static S3_FLASH_120M_STR: Eye = Eye { steps: 4, points: &[((1, 0), 0), ((0, 0), 1), ((1, 1), -2), ((2, 3), -5)], good: (1, 4), repeats: false };
/// ESP32-C5 flash and quad PSRAM, 80 MHz STR from an 80 MHz core: `[2]..[7] good`, the other of 14
/// bad, index 4 ([esp-idf #18114](https://github.com/espressif/esp-idf/issues/18114)).
pub static C5_80M_STR: Eye = Eye { steps: 6, points: &[((2, 2), -6), ((2, 1), -5), ((2, 0), -4), ((0, 0), 3), ((3, 1), -8), ((2, 3), -7)], good: (2, 6), repeats: false };

#[cfg(test)]
mod tests {
    use super::*;

    /// The points of a table of ESP-IDF v5.5/v6.1 (mode, num, extra dummy) that read well.
    fn good(eye: &Eye, table: &[(u8, u8, i32)]) -> Vec<usize> { (0..table.len()).filter(|&i| { let (m, n, d) = table[i]; !eye.misses(m, n, d) }).collect() }

    #[test]
    fn the_vendor_tables_read_as_real_chips_print() {
        let s3 = [(0, 0, 0), (4, 2, 2), (2, 1, 2), (4, 1, 2), (1, 0, 1), (4, 0, 2), (0, 0, 1), (4, 2, 3), (2, 1, 3), (4, 1, 3), (1, 0, 2), (4, 0, 3), (0, 0, 2), (4, 2, 4)];
        assert_eq!(good(&S3_PSRAM_80M_DTR, &s3), [0, 3, 4, 5, 6, 9, 10, 11, 12]);
        let c5 = [(2, 2, 1), (2, 1, 1), (2, 0, 1), (0, 0, 0), (3, 1, 2), (2, 3, 2), (2, 2, 2), (2, 1, 2), (2, 0, 2), (0, 0, 1), (3, 1, 3), (2, 3, 3), (2, 2, 3), (2, 1, 3)];
        assert_eq!(good(&C5_80M_STR, &c5), [2, 3, 4, 5, 6, 7]);
        // best point = end - length / 2 = 2
        let flash = [(1, 0, 0), (0, 0, 0), (1, 1, 1), (2, 3, 2), (1, 0, 1), (0, 0, 1), (1, 1, 2), (2, 3, 3), (1, 0, 2), (0, 0, 2), (1, 1, 3), (2, 3, 4)];
        assert_eq!(good(&S3_FLASH_120M_STR, &flash), [1, 2, 3, 4]);
    }
}
