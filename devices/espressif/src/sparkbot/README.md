# Espressif SparkBot

ESP32-S3 desk robot head with a 1.54" 240x240 TFT LCD (ST7789, SPI), an OV2640 camera on a
fold-out arm and an ES8311 codec; it docks onto an optional tracked chassis.

Emulated as `--device esp-sparkbot` ([mod.rs](mod.rs), [device.toml](device.toml)): the ST7789,
the ES8311, the OV2640 on the codec's I2C bus, the BMI270 and the BOOT key. Pins from xiaozhi's
board code. Firmware: [firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-S3, in ESP32-S3-WROOM-1-N16R8, 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: 1.54" 240x240 TFT LCD (ST7789, SPI)
- Audio: ES8311; mics: 1 x B4013AM422-42; duplex full, echo reference codec-internal
- Camera: OV2640

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| mic | [B4013AM422-42](../../../../crates/chips/src/audio/b4013am422_42) | analog |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| camera | [OV2640](../../../../crates/chips/src/camera/ov2640) | DVP |
| imu | [BMI270](../../../../crates/chips/src/motion/bmi270) | I2C |

Other parts: ESP32-C2 (controller of the optional tank chassis, with 2x N20 motors and RGB boards)

## Links

- product and hardware design: https://oshwhub.com/esp-college/esp-sparkbot
- dev blog: https://developer.espressif.com/blog/2025/04/esp32-s3-sparkbot/
- board manager: https://docs.espressif.com/projects/esp-board-manager/en/latest/references/boards/esp_sparkbot.html
- firmware: [esp_sparkbot (gitee esp-friends)](https://gitee.com/esp-friends/esp_sparkbot),
  [xiaozhi board espressif/esp-sparkbot](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/espressif/esp-sparkbot),
  [esp_sparkbot BSP component](https://components.espressif.com/components/espressif2022/esp_sparkbot)

## Looks

- 1.3" 240x240 LCD (per the dev blog); the camera on its arm on top; USB-C; about 100 x 90 x 40 mm
  (an estimate from a retailer listing)
- inputs: capacitive keys on top and sides (ESP32-S3 touch pads through an FPC); BOOT (GPIO 0);
  BMI270 at 0x68
- battery: LiPo 3.7 V (dev blog: 2000 mAh; oshwhub lists a small, low-capacity cell as a known
  issue)

## Known discrepancies

- xiaozhi gives GPIO 46 to both the backlight and the codec's PA line, and the speaker stage is
  not documented, so the ES8311's output is taken to reach the speaker directly. The amplifier,
  charger and DC-DC parts and the battery's capacity are unconfirmed.
- The BMI270's address is the README's.
- The head's touch pads, the tracked chassis (UART) and the battery are not modelled.
- The head's size and the places of its parts are estimates.
- esp_friends_boards lists the audio as the internal ADC with no codec, contradicting the ES8311
  in xiaozhi and the README (perhaps a different revision).

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden (recorded here); they reached 3 of 4 modelled parts, not bmi270 ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
