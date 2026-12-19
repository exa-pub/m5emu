# Espressif ESP-HI

ESP32-C3 board with a 0.96" 160x80 TFT LCD (ST7735 (per xiaozhi init table; not on a published schematic), SPI) display; audio: NS4150B.

Research records: `espressif-esp-hi` (fit poor). Emulated as `--device esp-hi` ([mod.rs](mod.rs), [device.toml](device.toml)): the ST7735
face, the four WS2812, the three keys, the speaker's enable and the four servos' PWM. Proven with
xiaozhi v2.6.0: it draws the dog's face and Wi-Fi setup, and BOOT starts the audio test.

Known discrepancies: the glass's place in the ST7735's RAM is xiaozhi's gap and its colours are
taken as not inverted (xiaozhi sends no INVON); the microphone (the C3's ADC in continuous mode)
and the speaker (I2S in PDM mode) are not modelled — the firmware's ADC reads time out; the servos
are shown as their PWM duty; the head's size and the places of its parts are estimates.

## Summary

- SoC: ESP32-C3, in ESP32-C3-MINI-1-N4, 1 cores at 160 MHz; 4 MB flash, no PSRAM
- Display: 0.96" 160x80 TFT LCD (ST7735 (per xiaozhi init table; not on a published schematic), SPI)
- Audio: NS4150B; mics: 1 x GMI4015P-2C-42DB; duplex full, echo reference software-only

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-C3](../../../../crates/soc/esp32c3) |  |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| mic | [GMI4015P-2C-42DB](../../../../crates/chips/src/audio/gmi4015p_2c_42db) | analog |
| display | [ST7735](../../../../crates/chips/src/display/st7735s) | SPI |
| power | [TP5000](../../../../crates/chips/src/power/tp5000) | none |

Other parts: LMV321IDBVR (mic preamp); WS2812B-4020 (RGB LEDs (x4)); SG92R servo (4 leg servos (robot dog base))

## Links

- product: https://oshwhub.com/esp-college/esp-hi
- schematic: https://www.pcbway.com/project/shareproject/ESP_HI_Integrating_Xiaozhi_AI_into_a_Robot_Dog_3410577d.html
- firmware: [xiaozhi board espressif/esp-hi](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/espressif/esp-hi)
- firmware: [ESP Friends source (gitee)](https://gitee.com/esp-friends)
- firmware: [esp_friends_boards (ESP Board Manager) esp_hi](https://components.espressif.com/components/espressif/esp_friends_boards)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- inputs: button: BOOT GPIO9, MOVE_WAKE GPIO0, AUDIO_WAKE GPIO1; sensor: mercury tilt switch - shake detection; not fitted by default since V1.1
- battery: LiPo 702040 500 mAh (in dog base)

## Confidence

medium - Module, amp, mic, LDO, charger from PCBWay mirror BOM and oshwhub text; schematic only as PNG (not read). Display controller is inferred from the xiaozhi init table (named st7735 but driven via esp_lcd_ili9341; config.h says LCD_TYPE_ST7789_SERIAL) - census hint ILI9341 is the driver name, not the chip. Mic maker unknown.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 2 with console checks, 1 with a golden recorded from the emulator; they reached 1 of 2 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
