# Du ChatX Wi-Fi (嘟嘟开发板)

ESP32-S3 board with a 128x160 TFT LCD (ST7789 (driver used; panel IC unverified), SPI) display; audio: unnamed.

Research records: `du-chatx` (fit partial). Emulated as `--device du-chatx` ([mod.rs](mod.rs), [device.toml](device.toml)): the 128 x 160
panel, the I2S microphone and amplifier, the WS2812, BOOT, the charger's status on GPIO 6. Proven
with xiaozhi v2.6.0 (`du-chatx`): it boots to the Wi-Fi configuration screen and plays its
prompt; BOOT starts the audio test.

Known discrepancies: the panel's controller is taken to be an ST7735S (132 x 162 RAM, the glass
at (2, 1), turned half round) from xiaozhi's offsets and mirrors; the board is taken to be on USB
and charging (GPIO 6 high; the latch on GPIO 1 does not switch it off); the battery ADC is not
modelled; microphone and amplifier are unnamed; the looks are guesses.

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

- firmware images to test with: [firmware.toml](firmware.toml)
- firmware: [xiaozhi board](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/du-chatx)
- sources: [github.com](https://github.com/78/xiaozhi-esp32/pull/128)

## Looks

- inputs: BOOT GPIO0
- battery: ADC1 CH5 voltage, charge-detect GPIO6; capacity unknown

## Confidence

low - Code only. PR #128 author calls it his own open-source circuit board, but no design files were found. PSRAM octal and 16 MB flash are only implied by the xiaozhi ESP32-S3 defaults (sdkconfig.defaults.esp32s3: SPIRAM_MODE_OCT; 16m partition table); no hardware source found.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden recorded from the emulator; they reached 3 of 3 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 3 guesses marked in the code.
