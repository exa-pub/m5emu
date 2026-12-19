# Du ChatX Wi-Fi (嘟嘟开发板)

ESP32-S3 voice board with a 128x160 TFT LCD, an I2S microphone and amplifier, a WS2812 and a
battery. Its author calls it his own open-source circuit board
([pull request](https://github.com/78/xiaozhi-esp32/pull/128)), but no design files are
published; it is known from the board code only.

Emulated as `--device du-chatx` ([mod.rs](mod.rs), [device.toml](device.toml)): the 128 x 160
panel, the I2S microphone and amplifier, the WS2812, BOOT, the charger's status on GPIO 6.
Firmware: [firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; flash size unknown, PSRAM unknown
- Display: 128x160 TFT LCD (ST7789 (driver used; panel IC unverified), SPI)
- Audio: unnamed; mics: ? x I2S; duplex full, echo reference software-only

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| mic | [I2S mic (part not named)](../../../../crates/chips/src/audio/i2s_mic) | I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| amp | [I2S amp (part not named)](../../../../crates/chips/src/audio/i2s_amp) | I2S |

## Links

- [xiaozhi board](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/du-chatx)

## Looks

- inputs: BOOT GPIO 0
- battery: voltage on ADC1 CH5, charge detect GPIO 6; capacity unknown

## Known discrepancies

- The panel's controller is taken to be an ST7735S (132 x 162 RAM, the glass at (2, 1), turned
  half round) from xiaozhi's offsets and mirrors.
- The board is taken to be on USB and charging (GPIO 6 high; the latch on GPIO 1 does not switch
  it off); the battery ADC is not modelled.
- Microphone and amplifier are unnamed; the looks are guesses.
- Octal PSRAM and 16 MB flash are only implied by xiaozhi's ESP32-S3 defaults
  (sdkconfig.defaults.esp32s3: SPIRAM_MODE_OCT; the 16m partition table).

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden (recorded here); they reached 3 of 3 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 3 guesses marked in the code.
