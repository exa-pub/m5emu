# XOrigin AiPi-Lite

ESP32-S3 AI companion with a 128x128 TFT LCD (SPI) and an ES8311 codec.

Emulated as `--device aipi-lite` ([mod.rs](mod.rs), [device.toml](device.toml)), firmware in
[firmware.toml](firmware.toml): the panel, the ES8311 with its amplifier enable, the WS2812, the
talk and power keys, the charger's status on GPIO 8. Pins from xiaozhi and an independent
ESPHome trace, which agree. The factory nvs at 0x9000 holds the device's credentials: back it up
before flashing.

## Summary

- SoC: ESP32-S3, in ESP32-S3-WROOM (exact variant not stated), 2 cores at 240 MHz; 16 MB flash,
  8 MB octal PSRAM (from a community self-host project, not a vendor sheet)
- Display: 128x128 TFT LCD (ST7789 in xiaozhi; ST7735 in the community ESPHome trace (unresolved), SPI)
- Audio: ES8311; mics: 1 x analog; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| display (alt) | [ST7735](../../../../crates/chips/src/display/st7735s) | SPI |

Other parts: WS2812 (GPIO 46, per the ESPHome trace)

## Links

- product: https://aipi.com/products/aipi-lite
- [xiaozhi board](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/xorigin/aipi-lite),
  [xiaozhi PR 1330](https://github.com/78/xiaozhi-esp32/pull/1330)
- [ESPHome template (community)](https://github.com/sticks918/AIPI-Lite-ESPHome)
- [Heretikio/aipi-lite-selfhost](https://github.com/Heretikio/aipi-lite-selfhost),
  [amazon.com](https://www.amazon.com/AIPI-Lite-Customizable-Character-Real-Time-Interactive/dp/B0FQNNVV36)

## Looks

- case: small plastic body with magnets on a separate 450 mAh battery module; blue, red, green,
  yellow, orange ([product](https://aipi.com/products/aipi-lite)); back cover held by 4 screws;
  dimensions not published
- keys: right (talk, GPIO 42), left (power, wake and sleep, GPIO 1); BOOT under the cover at the
  bottom right of the module ([ESPHome notes](https://github.com/sticks918/AIPI-Lite-ESPHome));
  USB-C charging; one WS2812
- battery: Li-ion (ADC1 CH1, charge detect GPIO 8), capacity unknown; power latch GPIO 10

## Known discrepancies

- The panel's controller is unresolved (ST7789 in xiaozhi, ST7735 in a community trace) and is
  modelled as a DCS controller with 128 x 128 of RAM, BGR, mounted as xiaozhi's swap and mirror
  need.
- The board is taken to be on USB and charging (GPIO 8 high; the latch on GPIO 10 does not switch
  it off); the battery ADC is not modelled.
- The BOOT key under the cover is not drawn; the size is estimated.
- Unknown: the battery and the amplifier.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden (recorded here); they reached 2 of 2 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 3 guesses marked in the code.
