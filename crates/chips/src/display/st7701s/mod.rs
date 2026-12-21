//! Sitronix ST7701S: a driver for RGB-interface panels up to 480 × 864. Commands arrive on 3-line
//! serial, nine bits a word with D/C first (esp-iot-solution esp_lcd_st7701_rgb.c with its
//! 3-wire panel IO); the picture is the parallel RGB stream the SoC's LCD controller sends, not
//! a RAM (the model is `dcs::Panel` with `Interface::Rgb`). Command2 banks are selected with
//! `FF 77 01 00 00 1x` and left with `... 00`; while one is selected its registers shadow the DCS
//! commands (esp_lcd_st7701_interface.h L20-26). Mirroring is SDIR.SS (BK0 C7h bit 2) for
//! the source direction and MADCTL.ML for the gate direction (esp_lcd_st7701_rgb.c L322-345).
use super::{Interface, Pages, PanelSpec};

/// `FF 77 01 00 00 xx`: bit 4 of xx selects bank xx & 0Fh of Command2 (esp-iot-solution
/// esp_lcd_st7701_interface.h L20-26; the driver leaves Command2 before every DCS command,
/// esp_lcd_st7701_rgb.c L214-223).
pub const COMMAND2: Pages = Pages { command: 0xff, prefix: &[0x77, 0x01, 0x00, 0x00], on: 0x10 };

pub const ST7701S: PanelSpec = PanelSpec { interface: Interface::Rgb, pages: Some(COMMAND2), ..PanelSpec::dcs("ST7701S", 480, 480, [0, 0, 0]) };
pub const ST7701S_480X854: PanelSpec = PanelSpec { name: "ST7701S-480x854", mem_height: 854, height: 854, ..ST7701S };

/// A normally-black IPS glass, which its init table turns right with INVON (Waveshare's
/// ESP32-S3-Touch-LCD-4B: the factory firmware's table sends 21h and its UI is dark).
pub const ST7701S_IPS: PanelSpec = PanelSpec { name: "ST7701S-IPS", ips: true, ..ST7701S };

/// The MIPI-DSI side of the same controller with 480 × 800 glass (Waveshare's
/// ESP32-P4-WIFI6-Touch-LCD-4.3, Guition's JC4880P443): commands as DSI packets, the picture as the
/// SoC's DPI stream. The driver reads RDDID (04h) and fails its init without an answer
/// (esp-iot-solution `esp_lcd_st7701_mipi.c` `panel_st7701_init`, L222-224) but only logs the bytes;
/// 88h 80h 00h is a **guess**, as no datasheet of the MIPI variant is at hand.
pub const ST7701S_DSI_480X800: PanelSpec = PanelSpec { name: "ST7701S-DSI", interface: Interface::Dsi, id: [0x88, 0x80, 0x00], mem_height: 800, height: 800, ..ST7701S };

pub const SPECS: &[PanelSpec] = &[ST7701S, ST7701S_480X854, ST7701S_IPS, ST7701S_DSI_480X800];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::{dcs::Panel, test_util::*, Display};

    /// esp_lcd_st7701_rgb.c vendor_specific_init_default (L163)
    const INIT: &[(u8, &[u8])] = &[(0xff, &[0x77, 0x01, 0x00, 0x00, 0x13]), (0xef, &[0x08]), (0xff, &[0x77, 0x01, 0x00, 0x00, 0x10]), (0xc0, &[0x3b, 0x00]), (0xc1, &[0x10, 0x02]), (0xc2, &[0x20, 0x06]), (0xcc, &[0x10]), (0xb0, &[0x00, 0x13, 0x5a, 0x0f, 0x12, 0x07, 0x09, 0x08, 0x08, 0x24, 0x07, 0x13, 0x12, 0x6b, 0x73, 0xff]), (0xb1, &[0x00, 0x13, 0x5a, 0x0f, 0x12, 0x07, 0x09, 0x08, 0x08, 0x24, 0x07, 0x13, 0x12, 0x6b, 0x73, 0xff]), (0xff, &[0x77, 0x01, 0x00, 0x00, 0x11]), (0xb0, &[0x8d]), (0xb1, &[0x48]), (0xb2, &[0x89]), (0xb3, &[0x80]), (0xb5, &[0x49]), (0xb7, &[0x85]), (0xb8, &[0x32]), (0xc1, &[0x78]), (0xc2, &[0x78]), (0xd0, &[0x88]), (0xe0, &[0x00, 0x00, 0x02]), (0xe1, &[0x05, 0xc0, 0x07, 0xc0, 0x04, 0xc0, 0x06, 0xc0, 0x00, 0x44, 0x44]), (0xe2, &[0x00, 0x00, 0x33, 0x33, 0x01, 0xc0, 0x00, 0x00, 0x01, 0xc0, 0x00, 0x00, 0x00]), (0xe3, &[0x00, 0x00, 0x11, 0x11]), (0xe4, &[0x44, 0x44]), (0xe5, &[0x0d, 0xf1, 0x10, 0x98, 0x0f, 0xf3, 0x10, 0x98, 0x09, 0xed, 0x10, 0x98, 0x0b, 0xef, 0x10, 0x98]), (0xe6, &[0x00, 0x00, 0x11, 0x11]), (0xe7, &[0x44, 0x44]), (0xe8, &[0x0c, 0xf0, 0x10, 0x98, 0x0e, 0xf2, 0x10, 0x98, 0x08, 0xec, 0x10, 0x98, 0x0a, 0xee, 0x10, 0x98]), (0xeb, &[0x00, 0x01, 0xe4, 0xe4, 0x44, 0x88, 0x00]), (0xed, &[0xff, 0x04, 0x56, 0x7f, 0xba, 0x2f, 0xff, 0xff, 0xff, 0xff, 0xf2, 0xab, 0xf7, 0x65, 0x40, 0xff]), (0xef, &[0x10, 0x0d, 0x04, 0x08, 0x3f, 0x1f]), (0xff, &[0x77, 0x01, 0x00, 0x00, 0x00]), (0x11, &[]), (0x29, &[])];

    #[test]
    fn three_wire_bringup_then_rgb_frames() {
        let mut p = Panel::new(ST7701S);
        // panel_st7701_init L214-262: leave Command2, MADCTL, COLMOD, the table
        cmd3(&mut p, 0xff, &[0x77, 0x01, 0x00, 0x00, 0x00]);
        cmd3(&mut p, 0x36, &[0x00]);
        cmd3(&mut p, 0x3a, &[0x55]);
        for &(c, params) in INIT { cmd3(&mut p, c, params); }
        assert!(p.on && !p.sleeping, "SLPOUT and DISPON at the end of the table, in Command1");
        assert_eq!(p.madctl, 0x00, "B0h..EFh inside the banks did not reach the DCS registers");
        let frame: Vec<u8> = (0..480 * 480u32).flat_map(|i| (if i % 480 == 0 { 0xf800u16 } else { 0 }).to_le_bytes()).collect();
        p.rgb_frame(480, 480, &frame);
        assert_eq!(p.frame()[480], 0xf800);
        // panel_st7701_mirror(true, false) by command: BK0, SDIR = SS, leave, MADCTL
        cmd3(&mut p, 0xff, &[0x77, 0x01, 0x00, 0x00, 0x10]);
        cmd3(&mut p, 0xc7, &[0x04]);
        cmd3(&mut p, 0xff, &[0x77, 0x01, 0x00, 0x00, 0x00]);
        cmd3(&mut p, 0x36, &[0x00]);
        p.rgb_frame(480, 480, &frame);
        let f = p.frame();
        assert_eq!((f[480], f[480 + 479]), (0, 0xf800));
    }
}
