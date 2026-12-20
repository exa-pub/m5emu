# Kevin Yuying 3.13-inch LCD (鱼鹰科技)

ESP32-S3 voice board (OSPTEK devkit ESP32-TPCB313, sold by Spotpear) with a 3.13" 376x960 bar
LCD (GC9503V, RGB) and an ES8311 codec with an on-board amplifier.

Emulated as `--device kevin-yuying-313lcd` ([mod.rs](mod.rs), [device.toml](device.toml)): the
GC9503 bar panel set up over 3-wire SPI and fed by the SoC's RGB interface, the ES8311 with its
amplifier, BOOT. Firmware: [firmware.toml](firmware.toml).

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

- product: https://spotpear.cn/shop/ESP32-S3-N16R8-AI-DeepSeek-XiaoZhi-XiaGe-Qwen-DouBao-3.13-inch-LCD/ESP32-S3-AI-3.13inch-LCD-EN.html
- devkit README and pinout: https://github.com/osptek/devkit-313_voice_lcd
- guide with schematic: https://github.com/osptek/devkit-313_voice_lcd/blob/main/docs/ESP32-S3-313LCD_%E4%BD%BF%E7%94%A8%E6%8C%87%E5%8D%97_2025.01.22.pdf
- panel: https://github.com/osptek/display-tft-3.13inch-376x960
- source: [xiaozhi board kevin/yuying-313lcd](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/kevin/yuying-313lcd),
  [Kevincoooool's branch yuying_3.13_lcd (gitee)](https://gitee.com/Kevincoooool/xiaozhi-esp32/tree/yuying_3.13_lcd)

## Looks

- sold bare or with a 3D-printed case (Case-A or Case-B); a dimension drawing image on the
  Spotpear page
- the bar LCD on an FPC; keys Reset, Boot (GPIO 0, hold to talk), Power switch; USB-C; MX1.25
  battery and speaker sockets; green power and red charge LEDs
- battery: 1S 3.7 V Li-ion on MX1.25 (not included)

## Known discrepancies

- The GC9503 model shows a 376 × 960 picture (the GC9503CV the OSPTEK docs name is specified to
  480 × 864).
- The amplifier is not named; the battery is not modelled.
- Not named either: the microphone part and the speaker's spec.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden (recorded here); they reached 2 of 2 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
