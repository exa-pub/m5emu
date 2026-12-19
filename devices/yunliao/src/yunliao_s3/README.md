# Yunliao S3 (小智云聊)

ESP32-S3 xiaozhi speaker with a 2.8" 320x240 IPS LCD (ST7789, SPI), an ES8388 codec, an ML307R 4G
module, a Bluetooth audio module and a 2000 mAh battery (its README); known from its code and
README only.

Emulated as `--device yunliao-s3` ([mod.rs](mod.rs), [device.toml](device.toml)): the ST7789, the
ES8388 with its amplifier enable, the key, USB presence on GPIO 47. Firmware:
[firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; flash size unknown, PSRAM unknown
- Display: 2.8" 320x240 IPS LCD (ST7789, SPI)
- Audio: ES8388; mics: ? x analog; duplex full, echo reference board-loopback (unverified: the
  ES8388's right input as xiaozhi's Es8388AudioCodec reads it, no schematic; wired in the model)

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8388](../../../../crates/chips/src/audio/es8388) | I2C + I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| modem | [ML307](../../../../crates/chips/src/radio/ml307) | UART (AT) |

## Links

- sources: [xiaozhi board](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/yunliao-s3),
  [xiaozhi PR 1179](https://github.com/78/xiaozhi-esp32/pull/1179)

## Looks

- inputs: a single key on GPIO 2 (power, wake, 4G/Wi-Fi switch, AEC mode, re-provisioning by
  click count)

## Known discrepancies

- Not modelled: the ML307R, the Bluetooth audio module (its link line reads low), the PMU's
  battery indicator and the 5 V boost.
- The speaker is taken from the ES8388's first output pair.
- The glass's mounting is what xiaozhi's swap and mirror need.
- The looks are guesses.
- Unverified: the maker, the PMU part, the amp, the mic; the memory sizes are xiaozhi's ESP32-S3
  defaults (octal PSRAM, 16 MB partition table).

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden (recorded here); they reached 2 of 3 modelled parts, not ml307 ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
