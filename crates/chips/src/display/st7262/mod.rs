//! Sitronix ST7262: the source and gate driver of RGB-interface TFT panels (800 × 480 on
//! Waveshare's 4.3" and 7" boards). The boards' firmware never addresses it: the SoC's LCD
//! controller streams pixels from PSRAM through ESP-IDF's generic RGB panel driver
//! (`esp_lcd_panel_rgb.c`), and the panel shows them from power-on (ST7262E43 datasheet V0.1:
//! the RGB interface with DE and SYNC modes, its mode and scan direction set by strapping pins,
//! not registers). The model is `dcs::Panel` with `Interface::Rgb` and `awake_at_reset`; it takes
//! no commands. Guesses: the strapping pins select top-to-bottom, left-to-right scan (a board
//! that mirrors does it in its pixel stream); the picture is RGB565 as the SoC sends it.
use super::{Interface, PanelSpec};

pub const ST7262: PanelSpec = PanelSpec { interface: Interface::Rgb, awake_at_reset: true, ..PanelSpec::dcs("ST7262", 800, 480, [0, 0, 0]) };

pub const SPECS: &[PanelSpec] = &[ST7262];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::{dcs::Panel, Display};

    /// No set-up: an RGB frame shows at once.
    #[test]
    fn shows_the_rgb_stream_from_power_on() {
        let mut p = Panel::new(ST7262);
        assert!(p.on && !p.sleeping);
        let mut frame = vec![0u8; 800 * 480 * 2];
        frame[2 * 801..2 * 801 + 2].copy_from_slice(&0x07e0u16.to_le_bytes());
        p.rgb_frame(800, 480, &frame);
        assert_eq!(p.frame()[801], 0x07e0);
    }
}
