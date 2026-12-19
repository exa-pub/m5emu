# XOrigin AiPi-Lite

ESP32-S3 board with a 128x128 TFT LCD (ST7789 in xiaozhi; ST7735 in the community ESPHome trace (unresolved), SPI) display; audio: ES8311.

Research records: `xorigin-aipi-lite` (fit ideal). Emulated as `--device aipi-lite` ([mod.rs](mod.rs), [device.toml](device.toml)): the 128 x 128
panel, the ES8311 with its amplifier enable, the WS2812, the talk and power keys, the charger's
status on GPIO 8. Proven with xiaozhi v2.6.0 (`xorigin-aipi-lite`): it boots to the Wi-Fi
configuration screen and plays its prompt; the talk key starts the audio test.

Known discrepancies: the panel's controller is unresolved (ST7789 in xiaozhi, ST7735 in a
community trace) and is modelled as a DCS controller with 128 x 128 of RAM, BGR, mounted as
xiaozhi's swap and mirror need; the board is taken to be on USB and charging (GPIO 8 high; the
latch on GPIO 10 does not switch it off); the battery ADC is not modelled; the BOOT key under
the cover is not drawn; the size is estimated.

## Summary

- SoC: ESP32-S3, in ESP32-S3-WROOM (exact variant not stated), 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: 128x128 TFT LCD (ST7789 in xiaozhi; ST7735 in the community ESPHome trace (unresolved), SPI)
- Audio: ES8311; mics: 1 x analog; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| display (alt) | [ST7735](../../../../crates/chips/src/display/st7735s) | SPI |

Other parts: WS2812 (RGB LED GPIO46 (per ESPHome trace))

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- product: https://aipi.com/products/aipi-lite
- firmware: [xiaozhi board](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/xorigin/aipi-lite)
- firmware: [ESPHome template (community)](https://github.com/sticks918/AIPI-Lite-ESPHome)
- sources: [Heretikio/aipi-lite-selfhost](https://github.com/Heretikio/aipi-lite-selfhost), [github.com](https://github.com/78/xiaozhi-esp32/pull/1330), [amazon.com](https://www.amazon.com/AIPI-Lite-Customizable-Character-Real-Time-Interactive/dp/B0FQNNVV36)

## Looks

- case: small plastic body with magnets; snaps onto a separate 450 mAh battery module; colours blue, red, green, yellow, orange ([product](https://aipi.com/products/aipi-lite)); back cover held by 4 screws
- buttons: right (talk, wired) and left (wake); BOOT under the cover at the bottom-right of the WROOM module ([ESPHome notes](https://github.com/sticks918/AIPI-Lite-ESPHome)); USB-C charging; one WS2812; dimensions not published
- inputs: right button GPIO42; left/power button GPIO1 (wake/sleep); BOOT button under the cover
- battery: Li-ion (ADC1 CH1, charge-detect GPIO8), capacity unknown; power latch GPIO10

## Confidence

medium - Pins from xiaozhi and an independent ESPHome trace agree; 16 MB flash / 8 MB octal PSRAM from a community self-host project (not a vendor sheet). Display controller conflicts (ST7789 vs ST7735), size, battery and amp unknown. Factory nvs at 0x9000 holds device credentials: back it up before flashing.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden recorded from the emulator; they reached 2 of 2 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 3 guesses marked in the code.
