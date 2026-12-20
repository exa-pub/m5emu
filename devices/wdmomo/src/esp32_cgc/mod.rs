//! WDMomo ESP32-CGC: open carrier boards for a plug-in classic ESP32 dev board (4 MB flash),
//! xiaozhi kits with a 128 × 128 TFT on SPI, an INMP441 microphone module and a MAX98357
//! amplifier module on separate I2S ports, BOOT and ASR keys and a lamp output. Two boards: the
//! ESP32-CGC (an 18650 holder, a socket for an ASR-PRO offline wake module, the panel picked in
//! menuconfig; xiaozhi's release builds the 128 × 128 ST7735) and the ESP32-CGC-144 (a 1.44"
//! panel, its backlight lit low; the battery build reads a charger on GPIO 36).
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 18, 23 | LCD SCLK, MOSI              | 26, 25, 32 | microphone SCK, WS, data      |
//! | 5, 2 | LCD CS, D/C (no reset)        | 14, 27, 33 | amplifier BCLK, LRCK, data    |
//! | 4    | backlight (PWM; CGC-144: low = lit) | 0, 13 | BOOT, ASR keys                |
//! | 12   | lamp                          | 36   | CGC-144: charger status (high = charging) |
//!
//! Pins from xiaozhi-esp32 `main/boards/wdmomo/esp32-cgc/config.h` (with `config.json`'s
//! `CONFIG_LCD_ST7735_128X128`) and `esp32-cgc-144/config.h` (its default `LCD_128X128`): the panel
//! driven by the ST7789 driver in SPI mode 0, BGR order, not inverted, mirrored in X and Y, at
//! offsets (2, 3); `esp32_cgc_144_board.cc`'s `PowerManager` on GPIO 36.
//!
//! Not modelled: the lamp, the ASR-PRO module and the battery's ADC. Guesses (in the README's
//! discrepancies): the panel is taken to be an ST7735S with 132 × 132 of RAM whose 128 × 128
//! glass sits at (2, 1), turned half round (as on the other ST7735S 128 × 128 modules): xiaozhi's
//! mirrors in both axes with offsets (2, 3) then put the picture two rows low; the CGC-144 is taken
//! to be on USB and charging (GPIO 36 high); the modules play and answer in the left slot.
use board_kit::{shared, Board, Device, Family, Lines, Rails, SpiBus, Wiring};
use chips::audio::{inmp441, max98357a, Src};
use chips::display::st7735s::ST7735S_128X128;
use chips::display::PanelSpec;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_LCD_DC: u8 = 2;
pub const PIN_BACKLIGHT: u8 = 4;
pub const PIN_LCD_CS: u8 = 5;
pub const PIN_ASR: u8 = 13;
pub const PIN_LCD_SCLK: u8 = 18;
pub const PIN_LCD_MOSI: u8 = 23;
pub const PIN_MIC_DATA: u8 = 32;
pub const PIN_SPK_DATA: u8 = 33;
pub const PIN_CHARGING: u8 = 36;

/// The 128 × 128 glass: an ST7735S module's, but not IPS (xiaozhi does not invert it).
pub const ST7735S_CGC: PanelSpec = PanelSpec { name: "ST7735S-128x128-CGC", ips: false, ..ST7735S_128X128 };

#[derive(Clone, Copy, PartialEq, Eq, Debug, emu_snap::Snap)]
pub enum Model { Cgc, Cgc144 }
impl Model {
    fn id(self) -> &'static str { match self { Model::Cgc => "esp32-cgc", Model::Cgc144 => "esp32-cgc-144" } }
}

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct CgcWiring(Model);
impl Wiring for CgcWiring {
    /// GPIO 4 lights the panel: high on the CGC, low on the CGC-144 (xiaozhi's
    /// DISPLAY_BACKLIGHT_OUTPUT_INVERT).
    fn rails(&self, lines: &Lines) -> Rails {
        let backlight = match self.0 { Model::Cgc => lines.average(PIN_BACKLIGHT, 0.0), Model::Cgc144 => 1.0 - lines.average(PIN_BACKLIGHT, 1.0) };
        Rails { backlight, ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_BACKLIGHT }
    fn load_ma(&self, r: &Rails) -> f64 { 110.0 + 40.0 * r.backlight }
    /// Guess: the CGC-144 on USB, its charger's status output saying charging.
    fn inputs(&self, _: &Rails, _: Option<&PanelSpec>) -> Vec<(u8, bool)> { if self.0 == Model::Cgc144 { vec![(PIN_CHARGING, true)] } else { Vec::new() } }
}

fn build(model: Model) -> Board {
    let spi = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(ST7735S_CGC, PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device(model.id()), CgcWiring(model))
        .with_key("boot", PIN_BOOT).with_key("asr", PIN_ASR)
        .with_audio_chip_out(PIN_SPK_DATA, &shared(max98357a::new(Src::Left)))
        .with_audio_chip_in(PIN_MIC_DATA, &shared(inmp441::new(false)))
        .with_spi(spi).ready()
}

pub fn board_cgc() -> Board { build(Model::Cgc) }
pub fn board_cgc_144() -> Board { build(Model::Cgc144) }

pub fn devices() -> Vec<Device> {
    vec![Device { info: family().device(Model::Cgc.id()), build: Box::new(board_cgc) }, Device { info: family().device(Model::Cgc144.id()), build: Box::new(board_cgc_144) }]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }

    #[test]
    fn the_144_is_lit_low() {
        let mut lines = Lines::default();
        lines.out_enable = 1 << PIN_BACKLIGHT;
        assert_eq!(CgcWiring(Model::Cgc144).rails(&lines).backlight, 1.0);
        assert_eq!(CgcWiring(Model::Cgc).rails(&lines).backlight, 0.0);
    }
}
