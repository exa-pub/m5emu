# Alientek ATK-DNESP32S3 Development Board (正点原子)

ESP32-S3 board with a 2.4" 320x240 TFT LCD (ST7789V, SPI) display; audio: ES8388 + MD8002A; camera: OV2640.

Research records: `alientek-atk-dnesp32s3` (fit good). Emulated as `--device atk-dnesp32s3` ([mod.rs](mod.rs), [device.toml](device.toml)): the
ST7789V module (its backlight on the XL9555's P1.0), the ES8388 with the amplifier enabled by
P0.2, the OV2640 module on its own SCCB bus (PWDN and RESET on P0.4 and P0.5), the four keys on
the expander, BOOT and the LED. Proven with xiaozhi v2.6.0 (`alientek-atk-dnesp32s3`): it finds
the camera, boots to the Wi-Fi configuration screen and plays its prompt; BOOT starts the audio
test.

Known discrepancies: the roles of P0.2 and of port 1's keys come from Alientek's BSP, not the
xiaozhi code; the buzzer, the RTC and the other expander lines are not modelled; the board's
size and the places on it are estimates.

## Summary

- SoC: ESP32-S3R8, in ATK-MWS3S (Alientek module, ESP32-S3R8 + 16 MB flash; silkscreen N16R8), 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: 2.4" 320x240 TFT LCD (ST7789V, SPI)
- Audio: ES8388 + MD8002A; mics: 1 x analog electret (ECM capsule, per schematic); duplex full, echo reference software-only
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
- firmware: [xiaozhi-esp32 board config alientek/atk-dnesp32s3](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/alientek/atk-dnesp32s3)
- firmware: [Alientek standard examples (ESP-IDF / Arduino / MicroPython), Baidu pan A盘](https://pan.baidu.com/s/1A19N218T66hs4PgRgdTqgQ)
- firmware: [TuyaOpen board support (ATK-DNESP32S3)](https://tuyaopen.ai/dev-boards)
- sources: [cnblogs.com](https://www.cnblogs.com/zdyz/p/18715431), [cnblogs.com](https://www.cnblogs.com/zdyz/p/19144928)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- inputs: buttons: BOOT (GPIO0), RESET, KEY0-KEY3 on XL9555 IO1_7..IO1_4; other: Buzzer on XL9555; user LED on GPIO1; potentiometer RV1 on board photo
- ports and extras: ATK-MODULE and wireless headers, UART headers

## Confidence

high - Vendor blog confirms ATK-MWS3S (ESP32-S3R8, 8 MB PSRAM) + 16 MB flash; vendor guide schematic shows ES8388, electret mic and MD8002A amp; display and camera are plug-in modules (ATK-MD0240 / OV2640), not on the PCB. Speaker rating and amp maker unverified.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden recorded from the emulator; they reached 4 of 4 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
