# RaspiAudio Muse Radio

ESP32-S3 board with a 320x240 TFT LCD (ST7789V, SPI) display; audio: ES8388.

Research records: `raspiaudio-muse-radio` (fit good). Emulated as `--device muse-radio` ([mod.rs](mod.rs), [device.toml](device.toml)): the
ST7789V, the ES8388 (the speaker on its second output, as the image routes it with the jack out),
the DAC mute, the two encoders, the mute and Assist keys and the key ladder. Proven with
RaspiAudio's ESPHome image (its "Ready for Home Assistant" setup screen).

Known discrepancies: the IR receiver and the battery are not modelled; the ladder's resting
voltage (3.3 V) is a guess.

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; 8 MB flash, 8 MB octal PSRAM
- Display: 320x240 TFT LCD (ST7789V, SPI)
- Audio: ES8388; mics: 2 x unnamed; duplex full, echo reference software-only

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8388](../../../../crates/chips/src/audio/es8388) | I2C + I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |

## Links

- product: https://raspiaudio.com/product/muse-radio/
- wiki: https://forum.raspiaudio.com/t/muse-radio-installation-documentation/1091
- firmware: [RASPIAUDIO esphomeRadio (Assist + Music Assistant, AEC)](https://github.com/RASPIAUDIO/esphomeRadio)
- firmware: [RaspiAudio USB loader (web)](https://apps.raspiaudio.com)
- firmware: [Muse_library (Arduino)](https://github.com/RASPIAUDIO/Muse_library)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- inputs: 2 clickable rotary encoders; 3 buttons; IR remote receiver (included remote)
- battery: 2 x 18650, 4000 mAh ("to confirm" on vendor page)
- ports and extras: SD slot, stereo headphone jack

## Confidence

medium - Codec/display/pins from the vendor ESPHome YAML; memory and power from the product page. Unknown: module part, display size and panel maker, amp part, mic part/type, charger IC. No schematic published.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 0 with console checks, 1 with a golden recorded from the emulator; they reached 2 of 2 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
