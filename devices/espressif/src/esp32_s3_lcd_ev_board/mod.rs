//! Espressif ESP32-S3-LCD-EV-Board with its sub board 2: an ESP32-S3-WROOM-1, a TCA9554 IO
//! expander, an ES8311 codec with an NS4150 amplifier, an ES7210 ADC with two analog
//! microphones, and on the sub board a 3.95" 480 × 480 GC9503CV RGB panel with an FT5x06 touch
//! panel.
//!
//! From esp-bsp `bsp/esp32_s3_lcd_ev_board` (pinned in the README): the panel takes its picture
//! on the 16-bit RGB bus (VSYNC 3, HSYNC 46, DE 17, PCLK 9, data 10-14, 21, 47/8, 48/18, 45,
//! 38-42, 2, 1) and its commands on a 3-wire SPI made of the TCA9554's (0x20) P1 (CS), P2 (SCK)
//! and P3 (SDA), bit-banged over I2C; P0 enables the NS4150 (`BSP_POWER_AMP_IO`). I2S: MCLK 5,
//! BCLK 16, LRCK 7, data out 6 to the ES8311 (0x18), in 15 from the ES7210 (0x41: esp-bsp
//! `BSP_ES7210_CODEC_ADDR` 0x82, L34). The FT5x06 (0x38) has no
//! interrupt or reset pin wired (`bsp_sub_board.c` L260-L261); the backlight is not switched.
//!
//! The main board's module tells the two revisions apart, and the BSP reads which by the PSRAM
//! size (`bsp_probe.c` L22-L37): with the N16R8 (MB v1.4 and earlier) I2C is on GPIO8 / GPIO18
//! and RGB data 6 / 7 on GPIO47 / GPIO48; with the N16R16V (MB v1.5) the two pairs swap.
//!
//! The ESP32-S3-LCD-EV-Board-2 is the v1.5 main board with sub board 3 (esp-bsp 850ee485): a 4.3" 800 × 480
//! ST7262E43 on the same RGB bus, which needs no commands (`bsp_sub_board.c` L171-L214, no
//! panel IO), and a GT1151 at 0x14 with no interrupt or reset pin wired (L276-L295,
//! `esp_lcd_touch_gt1151.h` L38); the BSP tells the sub boards apart by which touch address
//! answers (`bsp_probe.c` L40-L63).
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring, EXT_PIN, NO_PIN};
use chips::audio::es7210::Es7210;
use chips::audio::es8311::{self, Es8311};
use chips::audio::ns4150b::Ns4150b;
use chips::display::{gc9503::GC9503, st7262::ST7262, Panel};
use chips::io_expander::tca9554::{Pca953x, Variant};
use chips::io_expander::IoExpander;
use chips::touch::{ft5x06, gt1151};
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_I2S_OUT: u8 = 6;
pub const PIN_I2S_IN: u8 = 15;
/// TCA9554 pins
const IO_PA: u8 = 0;
const IO_LCD_CS: u8 = 1;
const IO_LCD_SCK: u8 = 2;
const IO_LCD_SDA: u8 = 3;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct EvWiring { amp: Shared<Ns4150b>, io: Shared<Pca953x> }
impl Wiring for EvWiring {
    fn rails(&self, _: &Lines) -> Rails {
        let pa = self.io.lock().unwrap().output(IO_PA) == Some(true);
        self.amp.lock().unwrap().set_ctrl(pa);
        Rails { backlight: 1.0, outputs: vec![("speaker", pa as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 0 }
    /// The panel's 3-wire SPI is the expander's P1-P3 (high while an input: its pull-up), the
    /// data line before the clock, so that a write that changes both is sampled with the new bit.
    fn ext_lines(&self) -> Vec<(u8, bool)> {
        let io = self.io.lock().unwrap();
        [IO_LCD_CS, IO_LCD_SDA, IO_LCD_SCK].iter().map(|&n| (EXT_PIN + n, io.output(n) != Some(false))).collect()
    }
}

#[derive(Clone, Copy, emu_snap::Snap)]
enum Mb { V1_4, V1_5 }

/// The sub board on the main board: 2 (3.95" 480 × 480 GC9503CV, FT5x06) or 3 (4.3" 800 × 480
/// ST7262E43, GT1151).
#[derive(Clone, Copy, PartialEq, emu_snap::Snap)]
enum Sub { Two, Three }

fn build(mb: Mb, sub: Sub) -> Board {
    let (id, sda, scl) = match (mb, sub) {
        (Mb::V1_4, _) => ("esp32-s3-lcd-ev-board-v1.4", 8, 18),
        (Mb::V1_5, Sub::Two) => ("esp32-s3-lcd-ev-board", 47, 48),
        (Mb::V1_5, Sub::Three) => ("esp32-s3-lcd-ev-board-2", 47, 48),
    };
    let io = shared(Pca953x::new(Variant::Tca9554));
    let bus = I2cBus::new(sda, scl).chip(0x20, &io);
    // sub board 2's touch and panel commands, or sub board 3's touch and glass
    let (bus, sub2, sub3) = if sub == Sub::Two {
        let touch = shared(ft5x06::new());
        let spi = SpiBus::new(EXT_PIN + IO_LCD_SCK, EXT_PIN + IO_LCD_SDA, None).panel(GC9503, EXT_PIN + IO_LCD_CS, NO_PIN);
        (bus.chip(0x38, &touch), Some((touch, spi)), None)
    } else {
        // with no reset or interrupt line from the SoC, the GT1151 answers at the address the
        // sub board's strapping of INT gives it at power-on: 0x14, where the BSP finds it (that
        // the strap, not a reset sequence, picks it is a guess)
        let mut gt = gt1151::new(800, 480);
        gt.addr = gt1151::ADDRESS_BACKUP;
        let (panel, touch) = (shared(Panel::new(ST7262)), shared(gt));
        (bus.chip(gt1151::ADDRESS_BACKUP, &shared(gt1151::Gt911At::new(&touch, gt1151::ADDRESS_BACKUP))), None, Some((panel, touch)))
    };
    let (codec, adc, amp) = (shared(Es8311::new()), shared(Es7210::new()), shared(Ns4150b::new()));
    let i2c = bus.chip(es8311::address(false), &codec).chip(0x41, &adc);
    let mut board = Board::new(family().device(id), EvWiring { amp: amp.clone(), io });
    if let Some((touch, spi)) = sub2 { board = board.with_touch(&touch, None, 480, 480).with_spi(spi); }
    if let Some((panel, touch)) = sub3 { board = board.with_display(&panel).with_touch(&touch, None, 800, 480); }
    board.with_key("boot", PIN_BOOT)
        // echo reference: the ES8311's DAC_AOUTLP/N into ADC_MIC3P/N (SCH_ESP32-S3-LCD-Ev-Board-
        // MB_V1.5 sheet "AEC")
        .with_audio_in(PIN_I2S_IN, &adc).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &amp).with_audio_reference(PIN_I2S_IN, PIN_I2S_OUT, chips::audio::es7210::MIC3)
        .with_i2c(i2c).ready()
}

pub fn board() -> Board { build(Mb::V1_5, Sub::Two) }
pub fn board_v1_4() -> Board { build(Mb::V1_4, Sub::Two) }
pub fn board_2() -> Board { build(Mb::V1_5, Sub::Three) }

pub fn devices() -> Vec<Device> {
    vec![Device { info: family().device("esp32-s3-lcd-ev-board"), build: Box::new(board) }, Device { info: family().device("esp32-s3-lcd-ev-board-v1.4"), build: Box::new(board_v1_4) },
         Device { info: family().device("esp32-s3-lcd-ev-board-2"), build: Box::new(board_2) }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use esp_soc::board::BoardModel;

    fn endpoint(b: &mut Board, addr: u8) -> Box<dyn esp_periph::i2c::I2cDevice> { b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == addr).unwrap().2 }
    fn out(b: &mut Board, v: u8) { let mut d = endpoint(b, 0x20); d.start(false); d.write(0x01); d.write(v); d.stop(); b.advance_to(0); }

    /// esp_lcd_panel_io_3wire_spi over the expander: CS low, nine bits per word on SDA with a
    /// rising SCK each, CS high. SLPOUT and DISPON switch the panel on.
    #[test]
    fn the_panel_takes_commands_bit_banged_through_the_expander() {
        let mut b = board();
        { let mut d = endpoint(&mut b, 0x20); d.start(false); d.write(0x03); d.write(0xf0); d.stop(); }   // P0-P3 outputs
        out(&mut b, 0x0f);
        let word = |b: &mut Board, dc: bool, v: u8, base: u8| {
            for bit in std::iter::once(dc).chain((0..8).map(|i| v & (0x80 >> i) != 0)) {
                let sda = if bit { 1 << IO_LCD_SDA } else { 0 };
                out(b, base | sda);                                   // SCK low, data set
                out(b, base | sda | 1 << IO_LCD_SCK);                 // rising edge
            }
        };
        for c in [0x11, 0x29] {
            out(&mut b, 0x0d);                                        // CS low (P1), SCK high
            word(&mut b, false, c, 0x01);
            out(&mut b, 0x0f);                                        // CS high
        }
        let p = b.panel().unwrap();
        assert!(p.status().on && !p.status().sleeping);
    }

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
