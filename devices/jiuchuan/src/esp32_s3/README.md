# Jiuchuan ESP32-S3 (九川智能)

九川科技's xiaozhi AI speaker: an ESP32-S3 with a 240x296 TFT LCD (GC9309NA, SPI); audio: ES8311.

Emulated as `--device jiuchuan-s3` ([mod.rs](mod.rs), [device.toml](device.toml)): the GC9309NA,
the ES8311 with its amplifier enable, the WS2812, BOOT, the active-high power key and the volume
keys. Firmware: [firmware.toml](firmware.toml).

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

- sources: [xiaozhi board](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/jiuchuan-s3),
  [xiaozhi PR 775](https://github.com/78/xiaozhi-esp32/pull/775)

## Looks

- inputs: BOOT (GPIO 0); power key (GPIO 3, long press, deep-sleep wake); Wi-Fi key (GPIO 6); CMD
  key (GPIO 7)
- battery: Li-ion, ADC1 CH3 (GPIO 4) voltage estimation; capacity unknown

## Known discrepancies

- The panel's orientation and colour order are inferred from the driver (it writes MADCTL 48h
  whatever mirroring is asked for); the GC9309NA's RAM is taken to be its 240x296 window.
- The board is taken to be on USB and charging (GPIO 4 high).
- The battery ADC and the TF card (on SDMMC in later board code) are not modelled.
- The amplifier and microphone are not named; the panel's size is unknown.
- The looks are a guess; the memory sizes are xiaozhi's ESP32-S3 defaults (octal PSRAM, 16 MB
  partition table), no hardware source found.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden (recorded here); they reached 2 of 2 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 2 guesses marked in the code.
