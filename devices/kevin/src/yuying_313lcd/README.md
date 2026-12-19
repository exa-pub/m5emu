# Kevin Yuying 3.13-inch LCD (鱼鹰科技)

ESP32-S3 board with a 3.13" 376x960 TFT LCD (GC9503V (OSPTEK panel docs say GC9503CV), RGB) display; audio: ES8311.

Research records: `kevin-yuying-313lcd` (fit ideal). Emulated as `--device kevin-yuying-313lcd` ([mod.rs](mod.rs), [device.toml](device.toml)):
the GC9503 bar panel set up over 3-wire SPI and fed by the SoC's RGB interface, the ES8311 with its
amplifier, BOOT. Proven with xiaozhi v2.6.0 (Wi-Fi setup screen; BOOT starts the audio test).

Known discrepancies: the GC9503 model shows a 376 × 960 picture (the GC9503CV the OSPTEK docs name
is specified to 480 × 864); the amplifier is not named; the battery is not modelled.

## Summary

- SoC: ESP32-S3, in ESP32-S3-WROOM-1-N16R8, 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: 3.13" 376x960 TFT LCD (GC9503V (OSPTEK panel docs say GC9503CV), RGB)
- Audio: ES8311; mics: 1 x analog MEMS; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| display | [GC9503](../../../../crates/chips/src/display/gc9503) | RGB |
| power | [ET9742](../../../../crates/chips/src/power/et9742) | none |

Other parts: CH343P (USB-UART, up to 6 Mbps, auto-download); I2C sensor connector (expansion)

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- product: https://spotpear.cn/shop/ESP32-S3-N16R8-AI-DeepSeek-XiaoZhi-XiaGe-Qwen-DouBao-3.13-inch-LCD/ESP32-S3-AI-3.13inch-LCD-EN.html
- wiki: https://github.com/osptek/devkit-313_voice_lcd
- schematic: https://github.com/osptek/devkit-313_voice_lcd/blob/main/docs/ESP32-S3-313LCD_%E4%BD%BF%E7%94%A8%E6%8C%87%E5%8D%97_2025.01.22.pdf
- datasheet: https://github.com/osptek/display-tft-3.13inch-376x960
- firmware: [xiaozhi board kevin/yuying-313lcd](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/kevin/yuying-313lcd)
- firmware: [Kevincoooool xiaozhi branch yuying_3.13_lcd (gitee)](https://gitee.com/Kevincoooool/xiaozhi-esp32/tree/yuying_3.13_lcd)
- sources: [xiaozhi-esp32: yuying-313lcd/kevin_yuying_313lcd.cc](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/kevin/yuying-313lcd/kevin_yuying_313lcd.cc)

## Looks

- sold bare or with a 3D-printed case (Case-A / Case-B) ([Spotpear](https://spotpear.cn/shop/ESP32-S3-N16R8-AI-DeepSeek-XiaoZhi-XiaGe-Qwen-DouBao-3.13-inch-LCD/ESP32-S3-AI-3.13inch-LCD-EN.html), dimension drawing image on that page)
- 3.13" 376x960 bar LCD on an FPC; buttons: Reset, Boot (hold to talk), Power; USB-C; MX1.25 battery and speaker sockets; green power and red charge LEDs
- inputs: BOOT button GPIO0 (hold to talk); reset button; power switch
- battery: 1S 3.7 V Li-ion on MX1.25 (not included)

## Confidence

high - OSPTEK devkit README (board ESP32-TPCB313) gives module, flash/PSRAM, GC9503V RGB display, ES8311, analog mic, on-board amp, ET9742, CH343P and full pinout matching the xiaozhi config. Amp part, mic part and speaker spec not named; vendor guide PDF (with schematic) not machine-readable here.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden recorded from the emulator; they reached 2 of 2 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
