# Alientek ATK-DNESP32S3 Development Board (正点原子)

Alientek's ESP32-S3 development board with an ES8388 codec, an electret microphone and an MD8002A
amplifier; its 2.4" 320x240 TFT LCD (ATK-MD0240, ST7789V, SPI) and OV2640 camera are plug-in
modules, not on the PCB.

Emulated as `--device atk-dnesp32s3` ([mod.rs](mod.rs), [device.toml](device.toml)): the ST7789V
module (its backlight on the XL9555's P1.0), the ES8388 with the amplifier enabled by P0.2, the
OV2640 module on its own SCCB bus (PWDN and RESET on P0.4 and P0.5), the four keys on the
expander, BOOT and the LED. Firmware: [firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-S3R8, in ATK-MWS3S (Alientek module, ESP32-S3R8 + 16 MB flash; silkscreen N16R8),
  2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: 2.4" 320x240 TFT LCD (ST7789V, SPI)
- Audio: ES8388 + MD8002A; mics: 1 x analog electret (ECM capsule, per schematic); duplex full,
  echo reference software-only
- Camera: OV2640

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8388](../../../../crates/chips/src/audio/es8388) | I2C + I2S |
| amp | [MD8002A](../../../../crates/chips/src/audio/md8002a) | analog (GPIO enable) |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| camera | [OV2640](../../../../crates/chips/src/camera/ov2640) | DVP |
| ioexp | [XL9555](../../../../crates/chips/src/io_expander/xl9555) | I2C |

## Links

- product: https://www.openedv.com/docs/boards/esp32/ATK-DNESP32S3.html
- wiki: https://www.openedv.com/thread-347618-1-1.html
- wiki: https://www.cnblogs.com/zdyz/p/18893313
- schematic: https://www.cnblogs.com/zdyz/p/19130706
- sources: [xiaozhi board alientek/atk-dnesp32s3](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/alientek/atk-dnesp32s3),
  [Alientek standard examples, Baidu pan A盘](https://pan.baidu.com/s/1A19N218T66hs4PgRgdTqgQ),
  [TuyaOpen board support](https://tuyaopen.ai/dev-boards),
  [vendor blog](https://www.cnblogs.com/zdyz/p/18715431),
  [vendor blog](https://www.cnblogs.com/zdyz/p/19144928)

## Looks

- keys: BOOT (GPIO 0), RESET, KEY0-KEY3 on XL9555 IO1_7..IO1_4; buzzer on the XL9555; user LED on
  GPIO 1; potentiometer RV1 on the board photo
- ports: ATK-MODULE and wireless headers, UART headers

## Known discrepancies

- The roles of P0.2 and of port 1's keys come from Alientek's BSP, not the xiaozhi code.
- The buzzer, the RTC and the other expander lines are not modelled.
- The board's size and the places on it are estimates.
- Unverified: the speaker's rating and the amp's maker.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden (recorded here); they reached 4 of 4 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
