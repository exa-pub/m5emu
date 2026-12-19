# FoloToy AI Passport (ESP32-C3)

ESP32-C3 board with a 240x320 TFT LCD (ST7789P3, SPI) display; audio: ES8311.

Research records: `folotoy-ai-passport` (fit poor). Emulated as `--device ai-passport` ([mod.rs](mod.rs), [device.toml](device.toml)): the
ST7789P3, the ES8311, the CW2017 fuel gauge (a new model) on a 500 mAh cell, and the three keys
on their ADC ladder. Proven with xiaozhi v2.6.0: it wakes the gauge, boots to its Wi-Fi setup
screen, and OK starts the audio test.

Known discrepancies: the codec is taken to drive the speaker directly (no amplifier is named);
the NFC tag and the power key are not modelled; where the glass, the keys and the port sit on the
card is an estimate.

## Summary

- SoC: ESP32-C3, 1 cores at 160 MHz; 8 MB flash, no PSRAM. No PSRAM.
- Display: 240x320 TFT LCD (ST7789P3, SPI)
- Audio: ES8311; mics: 1 x unnamed; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-C3](../../../../crates/soc/esp32c3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| power | [CW2017](../../../../crates/chips/src/power/cw2017) | I2C |

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- product: https://ai-passport.folotoy.cn/
- wiki: https://github.com/FoloToy/ai-passport/blob/main/docs/hardware-design/AI_HARDWARE_DEVELOPMENT_GUIDE.md
- pinout: https://github.com/FoloToy/ai-passport/blob/main/components/bsp/include/bsp_pins.h
- firmware: [FoloToy ai-passport BSP and demos (ESP-IDF 5.5.3)](https://github.com/FoloToy/ai-passport)
- firmware: [xiaozhi board folotoy/ai-passport](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/folotoy/ai-passport)

## Looks

- case: transparent card-style shell showing screen, board, NFC, mic, speaker and battery; 60 x 95 x 8.5 mm, 50 g, 500 mAh ([product](https://ai-passport.folotoy.cn/product/)); USB-C position and button layout not published
- inputs: UP/DOWN/OK buttons on one ADC ladder (GPIO0); hardware power button
- battery: 500 mAh (Wanli, profile in repo)

## Confidence

medium - SoC, codec, display, fuel gauge from the vendor hardware guide. Display diagonal, mic type, amp part, charger, price unknown.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden recorded from the emulator; they reached 3 of 3 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
