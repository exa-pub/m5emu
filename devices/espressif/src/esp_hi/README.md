# Espressif ESP-HI

ESP32-C3 robot dog head with a 0.96" 160x80 TFT LCD face, four WS2812, an analog microphone, an
NS4150B amplifier and four leg servos in its base.

Emulated as `--device esp-hi` ([mod.rs](mod.rs), [device.toml](device.toml)): the ST7735 face,
the four WS2812, the three keys, the speaker's enable and the four servos' PWM. Firmware:
[firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-C3, in ESP32-C3-MINI-1-N4, 1 core at 160 MHz; 4 MB flash, no PSRAM
- Display: 0.96" 160x80 TFT LCD (ST7735 (per xiaozhi init table; not on a published schematic),
  SPI)
- Audio: NS4150B; mics: 1 x GMI4015P-2C-42DB; duplex full, echo reference software-only

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-C3](../../../../crates/soc/esp32c3) |  |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| mic | [GMI4015P-2C-42DB](../../../../crates/chips/src/audio/gmi4015p_2c_42db) | analog |
| display | [ST7735](../../../../crates/chips/src/display/st7735s) | SPI |
| power | [TP5000](../../../../crates/chips/src/power/tp5000) | none |

Other parts: LMV321IDBVR (microphone preamp); WS2812B-4020 (x4); SG92R servos (x4, the robot dog
base)

## Links

- product: https://oshwhub.com/esp-college/esp-hi
- schematic and BOM: https://www.pcbway.com/project/shareproject/ESP_HI_Integrating_Xiaozhi_AI_into_a_Robot_Dog_3410577d.html
- source: [xiaozhi board espressif/esp-hi](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/espressif/esp-hi),
  [ESP Friends (gitee)](https://gitee.com/esp-friends),
  [esp_friends_boards (ESP Board Manager)](https://components.espressif.com/components/espressif/esp_friends_boards)

## Looks

- inputs: keys BOOT GPIO 9, MOVE_WAKE GPIO 0, AUDIO_WAKE GPIO 1; a mercury tilt switch for shake
  detection, not fitted by default since V1.1
- battery: LiPo 702040 500 mAh (in the dog base)

## Known discrepancies

- The display controller is inferred from xiaozhi's init table (named st7735 but driven through
  esp_lcd_ili9341; config.h says LCD_TYPE_ST7789_SERIAL); the schematic is published only as a
  picture.
- The glass's place in the ST7735's RAM is xiaozhi's gap and its colours are taken as not
  inverted (xiaozhi sends no INVON).
- The microphone (the C3's ADC in continuous mode) and the speaker (I2S in PDM mode) are not
  modelled — the firmware's ADC reads time out.
- The servos are shown as their PWM duty.
- The head's size and the places of its parts are estimates; the microphone's maker is unknown.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 2 with console checks, 1 with a golden (recorded here); they reached 1 of 2 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
