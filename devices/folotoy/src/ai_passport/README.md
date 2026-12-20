# FoloToy AI Passport (ESP32-C3)

ESP32-C3 card with a 240x320 TFT LCD (ST7789P3, SPI), an ES8311 codec, a CW2017 fuel gauge and
NFC, in a transparent card-style shell. SoC, codec, display and gauge are named in the vendor's
hardware guide.

Emulated as `--device ai-passport` ([mod.rs](mod.rs), [device.toml](device.toml)): the ST7789P3,
the ES8311, the CW2017 on a 500 mAh cell, and the three keys on their ADC ladder. Firmware:
[firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-C3, 1 core at 160 MHz; 8 MB flash, no PSRAM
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

- product: https://ai-passport.folotoy.cn/
- hardware guide: https://github.com/FoloToy/ai-passport/blob/main/docs/hardware-design/AI_HARDWARE_DEVELOPMENT_GUIDE.md
- pinout: https://github.com/FoloToy/ai-passport/blob/main/components/bsp/include/bsp_pins.h
- firmware: [FoloToy ai-passport BSP and demos (ESP-IDF 5.5.3)](https://github.com/FoloToy/ai-passport),
  [xiaozhi board folotoy/ai-passport](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/folotoy/ai-passport)

## Looks

- 60 x 95 x 8.5 mm, 50 g ([product](https://ai-passport.folotoy.cn/product/)); the shell shows
  the screen, board, NFC, microphone, speaker and battery
- inputs: UP/DOWN/OK keys on one ADC ladder (GPIO 0); hardware power key
- battery: 500 mAh (Wanli, its profile in the repository)

## Known discrepancies

- The codec is taken to drive the speaker directly (no amplifier is named).
- The NFC tag and the power key are not modelled.
- Where the glass, the keys and the port sit on the card is an estimate (the USB-C position and
  the key layout are not published).
- Unknown: the display's diagonal, the microphone type, the amplifier, the charger.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden (recorded here); they reached 3 of 3 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
