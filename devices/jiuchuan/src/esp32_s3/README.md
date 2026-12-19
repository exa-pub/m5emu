# Jiuchuan ESP32-S3 (九川智能)

ESP32-S3 board with a 240x296 TFT LCD (GC9309NA, SPI) display; audio: ES8311.

Research records: `jiuchuan-s3` (fit good). Emulated as `--device jiuchuan-s3` ([mod.rs](mod.rs), [device.toml](device.toml)): the
GC9309NA, the ES8311 with its amplifier enable, the WS2812, BOOT, the active-high power key and
the volume keys. Proven with xiaozhi v2.6.0 (`jiuchuan-s3`): it boots to the Wi-Fi configuration
screen and plays its prompt; volume + raises the volume.

Known discrepancies: the panel's orientation and colour order are inferred from the driver (it
writes MADCTL 48h whatever mirroring is asked for); the GC9309NA's RAM is taken to be its
240x296 window. The board is taken to be on USB and charging (GPIO 4 high); the battery ADC and
the TF card (on SDMMC in later board code) are not modelled; amplifier and microphone are not
named; the looks are a guess, memory sizes are xiaozhi's defaults.

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; flash size unknown, PSRAM unknown
- Display: 240x296 TFT LCD (GC9309NA, SPI)
- Audio: ES8311; mics: ? x analog; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| display | [GC9309NA](../../../../crates/chips/src/display/gc9309na) | SPI |

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- firmware: [xiaozhi board](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/jiuchuan-s3)
- sources: [github.com](https://github.com/78/xiaozhi-esp32/pull/775)

## Looks (from the research only)

- inputs: BOOT GPIO0; power button GPIO3 (long press, deep-sleep wake); Wi-Fi button GPIO6; CMD button GPIO7
- battery: Li-ion, ADC1 CH3 (GPIO4) voltage estimation; capacity unknown

## Confidence

low - Board code only; the README calls it 九川科技小智 AI 音箱 (a smart speaker). Panel size, amp, mic, battery capacity, PSRAM/flash not found. PSRAM octal and 16 MB flash are only implied by the xiaozhi ESP32-S3 defaults (sdkconfig.defaults.esp32s3: SPIRAM_MODE_OCT; 16m partition table); no hardware source found.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden recorded from the emulator; they reached 2 of 2 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 2 guesses marked in the code.
