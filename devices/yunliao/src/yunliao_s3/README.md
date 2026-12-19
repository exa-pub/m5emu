# Yunliao S3 (小智云聊)

ESP32-S3 board with a 2.8" 320x240 IPS LCD (ST7789, SPI) display; audio: ES8388.

Research records: `yunliao-s3` (fit good). Emulated as `--device yunliao-s3` ([mod.rs](mod.rs), [device.toml](device.toml)): the ST7789, the
ES8388 with its amplifier enable, the key, USB presence on GPIO 47. Proven with xiaozhi v2.6.0
(`yunliao-s3`): it boots to the Wi-Fi configuration screen (in its dark theme) and plays its
prompt; a click of the key starts the audio test.

Known discrepancies: the ML307R, the Bluetooth audio module (its link line reads low), the PMU's
battery indicator and the 5 V boost are not modelled; the speaker is taken from the ES8388's
first output pair; the glass's mounting is what xiaozhi's swap and mirror need; the looks are
guesses.

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; flash size unknown, PSRAM unknown
- Display: 2.8" 320x240 IPS LCD (ST7789, SPI)
- Audio: ES8388; mics: ? x analog; duplex full, echo reference board-loopback (unverified: the ES8388's right input as xiaozhi's Es8388AudioCodec reads it, no schematic; wired in the model)

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8388](../../../../crates/chips/src/audio/es8388) | I2C + I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| modem | [ML307](../../../../crates/chips/src/radio/ml307) | UART (AT) |

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- firmware: [xiaozhi board](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/yunliao-s3)
- sources: [github.com](https://github.com/78/xiaozhi-esp32/pull/1179)

## Looks

- inputs: single button GPIO2 (power, wake, 4G/Wi-Fi switch, AEC mode, re-provision by click count)
- battery: 2000 mAh (README)

## Confidence

low - Code and README only. Maker, PMU part, amp, mic, memory sizes unverified. PSRAM octal and 16 MB flash are only implied by the xiaozhi ESP32-S3 defaults (sdkconfig.defaults.esp32s3: SPIRAM_MODE_OCT; 16m partition table); no hardware source found.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden recorded from the emulator; they reached 2 of 3 modelled parts, not ml307 ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
