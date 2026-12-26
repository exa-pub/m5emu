//! GalaxyCore GC9503CV: a driver for RGB-interface panels up to 480 × 864 (the 3.95" 480 × 480
//! glass of the ESP32-S3-LCD-EV-Board's sub board 2). Commands arrive on 3-line serial, nine
//! bits a word with D/C first (esp-bsp `esp_lcd_gc9503` over the 3-wire panel IO, README L24);
//! the picture is the parallel RGB stream the SoC's LCD controller sends, not a RAM (the model
//! is `dcs::Panel` with `Interface::Rgb`). The vendor initialisation (`F0h`/`F1h` unlocks,
//! power, gamma, the GIP tables) leaves no state the picture depends on; SLPOUT, DISPON, INVON
//! and COLMOD are the DCS ones.
//!
//! The scan directions are GS and SS of vendor register `B1h` (datasheet V1.2 p. 156), which the
//! driver writes as its MADCTL (esp_lcd_gc9503.c L20-L23). Not modelled: reading back.
use super::{Interface, PanelSpec, StreamScan};

pub const GC9503: PanelSpec = PanelSpec { interface: Interface::Rgb, stream_scan: StreamScan::Gc9503, ..PanelSpec::dcs("GC9503", 480, 480, [0, 0, 0]) };

pub const SPECS: &[PanelSpec] = &[GC9503];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::{dcs::Panel, test_util::*, Display};

    /// esp_lcd_gc9503.c: the start of vendor_specific_init_default (L186-L190), then SLPOUT,
    /// DISPON; then an RGB frame.
    #[test]
    fn three_wire_bringup_then_rgb_frames() {
        let mut p = Panel::new(GC9503);
        for (c, params) in [(0xf0u8, &[0x55u8, 0xaa, 0x52, 0x08, 0x00][..]), (0xf6, &[0x5a, 0x87]), (0xc1, &[0x3f]), (0xfa, &[0x00, 0x00, 0x00, 0x04]), (0x3a, &[0x55]), (0x11, &[]), (0x29, &[])] {
            cmd3(&mut p, c, params);
        }
        assert!(p.on && !p.sleeping);
        let frame: Vec<u8> = (0..480 * 480u32).flat_map(|i| (if i == 481 { 0x07e0u16 } else { 0 }).to_le_bytes()).collect();
        p.rgb_frame(480, 480, &frame);
        assert_eq!(p.frame()[481], 0x07e0);
    }
}
