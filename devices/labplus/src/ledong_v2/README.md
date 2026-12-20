# Labplus Ledong V2

Labplus ESP32-S3 board with a 320x172 TFT LCD (JD9853, SPI) and an ES8388 codec; its pinout
matches the [mPython V3](../mpython_v3) (the same I2S and I2C pins), with an STM8 co-processor for
motors and battery, so it is likely a V3-derived robot or 'pro' board.

Emulated as `--device ledong-v2` ([mod.rs](mod.rs), [device.toml](device.toml)): the JD9853 glass
(no select line, its backlight on GPIO 34), the ES8388, keys A and B, the RGB LED, and the STM8
as a stub that takes xiaozhi's LCD-reset command, on quad PSRAM. xiaozhi v2.6.0's release image
of this board is built for xiaozhi's default octal PSRAM (the board's `config.json` adds nothing)
while the board carries quad PSRAM: it aborts in `octal_psram` and restarts, in m5emu as on the
board. [firmware.toml](firmware.toml) builds the same source for quad PSRAM.

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; 16 MB flash, 8 MB quad PSRAM (the board's xiaozhi README
  asks to switch the PSRAM to quad mode; Labplus's MicroPython port configures quad too)
- Display: 320x172 TFT LCD (JD9853 (driven with the ST7789 driver), SPI)
- Audio: ES8388; duplex full, echo reference software-only
- Camera: yes, sensor unnamed

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8388](../../../../crates/chips/src/audio/es8388) | I2C + I2S |
| display | [JD9853](../../../../crates/chips/src/display/jd9853) | SPI |
| display (alt) | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| ioexp | [STM8 (co-processor)](../../../../crates/chips/src/io_expander/stm8) | I2C |

Other parts: buzzer (IO21); RGB LED (IO16)

## Links

- sources: [xiaozhi board labplus/ledong-v2](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/labplus/ledong-v2),
  [Labplus MicroPython port labplus_Ledong_v2](https://github.com/labplus-cn/mpython_esp32s3/tree/dev/port/boards/labplus_Ledong_v2)
  (no vendor product page found)

## Looks

- inputs: A (IO0), B (IO46); touch keys P Y T H O N (I2C); 6-axis IMU, magnetometer and light
  sensor (I2C); sound trigger (IO6)
- battery: level read through the STM8 (3.3-4.2 V range)

## Known discrepancies

- Not modelled: the camera, the sensors, the touch keys, the buzzer and the STM8's motors,
  battery reading and reset of the LCD.
- The backlight's polarity, the glass's mounting and the board's outline are taken from the
  mPython V3 (no drawing or photo was found).
- The RGB LED is taken to be one WS2812.
- Unverified: the mics, amp, speaker, screen size and sensor parts.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden (recorded here); they reached 3 of 3 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
