//! Chipone CO5300: an AMOLED driver with the MIPI DCS command set on quad SPI (the model is
//! `dcs::Panel`): every selection starts with `opcode << 24 | command << 8`, 02h for a command,
//! 32h for pixels, 03h to read (esp-iot-solution esp_lcd_co5300_spi.c L23-25, L156-174). Its
//! luminance follows WRDISBV (51h), 00h after reset, 00h the lowest and FFh the highest
//! (datasheet V0.00, WRDISBV). The RAM size is not in the sources checked: 480 columns × 512
//! rows (a guess) holds every window the drivers address — 22..431 × 0..501 for the 410 × 502
//! glass (LovyanGFX Panel_CO5300.hpp init), 6..477 × 0..465 (esp_lcd_co5300_spi.c L219-220),
//! 16..383 for the 368 × 448 one (xiaozhi waveshare/esp32-s3-touch-amoled-1.8-v2/config.h L36,
//! whose v2.6.0 firmware runs on it). RDDID is not
//! known: it reads 00h (a guess).
use super::{Interface, PanelSpec};

pub const CO5300: PanelSpec = PanelSpec { interface: Interface::Qspi, emissive: true, brightness_reset: 0x00, ..PanelSpec::dcs("CO5300", 480, 512, [0, 0, 0]) };
pub const CO5300_466X466: PanelSpec = CO5300.glass("CO5300-466x466", 466, 466, 6, 0);
pub const CO5300_410X502: PanelSpec = CO5300.glass("CO5300-410x502", 410, 502, 22, 0);
pub const CO5300_368X448: PanelSpec = CO5300.glass("CO5300-368x448", 368, 448, 16, 0);
pub const CO5300_480X480: PanelSpec = CO5300.glass("CO5300-480x480", 480, 480, 0, 0);

pub const SPECS: &[PanelSpec] = &[CO5300, CO5300_466X466, CO5300_410X502, CO5300_368X448, CO5300_480X480];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::{dcs::Panel, test_util::*};

    #[test]
    fn esp_iot_solution_bringup_over_qspi() {
        // esp_lcd_co5300_spi.c: panel_co5300_reset sends SWRESET, panel_co5300_init MADCTL,
        // COLMOD, then the table at L212 (which wakes the panel and sets the brightness)
        let table: &[(u8, &[u8])] = &[(0xfe, &[0x00]), (0xc4, &[0x80]), (0x35, &[]), (0x53, &[0x20]), (0x51, &[0xff]), (0x63, &[0xff]), (0x2a, &[0x00, 0x06, 0x01, 0xdd]), (0x2b, &[0x00, 0x00, 0x01, 0xd1]), (0x11, &[]), (0x29, &[])];
        let mut p = Panel::new(CO5300_466X466);
        esp_lcd_bringup(&mut p, Wire::Qspi, false, 0x00, 0x55, table, false);
        assert_eq!((p.brightness, p.sleeping, p.on), (0xff, false, true));
        draw_bitmap(&mut p, Wire::Qspi, (6, 0), (0, 2), (10, 11), &[0xf8, 0x00, 0x00, 0x1f]);
        let f = p.frame();
        assert_eq!((f[10 * 466], f[10 * 466 + 1]), (0xf800, 0x001f));
        // the application dims it
        qspi(&mut p, 0x02, 0x51, &[0x00]);
        assert!(p.frame().iter().all(|&px| px == 0));
    }

    #[test]
    fn lovyangfx_410x502_window() {
        let mut p = Panel::new(CO5300_410X502);
        // Panel_CO5300.hpp list0: CASET 0016h..01AFh, RASET 0000h..01F5h, 16-bit pixels
        for (c, params) in [(0x3a, &[0x55][..]), (0x2a, &[0x00, 0x16, 0x01, 0xaf]), (0x2b, &[0x00, 0x00, 0x01, 0xf5]), (0x11, &[]), (0x51, &[0x01]), (0x29, &[]), (0x51, &[0x80])] {
            qspi(&mut p, 0x02, c, params);
        }
        qspi(&mut p, 0x32, 0x2c, &[0xff, 0xff]);
        assert_eq!(p.frame()[0], ((0x1f * 0x80 / 255) << 11) | ((0x3f * 0x80 / 255) << 5) | (0x1f * 0x80 / 255));
    }
}
