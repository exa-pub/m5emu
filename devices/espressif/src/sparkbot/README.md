# Espressif SparkBot

ESP32-S3 board with a 1.54" 240x240 TFT LCD (ST7789, SPI) display; audio: ES8311; camera: OV2640.

Research records: `espressif-esp-sparkbot` (fit good). Emulated as `--device esp-sparkbot` ([mod.rs](mod.rs), [device.toml](device.toml)): the
ST7789, the ES8311, the OV2640 on the codec's I2C bus, the BMI270 and the BOOT key. Proven with
xiaozhi v2.6.0: it finds the camera, boots to the Wi-Fi setup screen, and BOOT starts the audio
test.

Known discrepancies: xiaozhi gives GPIO 46 to both the backlight and the codec's PA line, and the
speaker stage is not documented, so the ES8311's output is taken to reach the speaker directly;
the BMI270's address is the README's; the head's touch pads, the tracked chassis (UART) and the
battery are not modelled; the head's size and the places of its parts are estimates.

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

Other parts: ESP32-C2 (tank chassis controller (optional accessory), 2x N20 motors, RGB boards)

## Links

- product: https://oshwhub.com/esp-college/esp-sparkbot
- wiki: https://developer.espressif.com/blog/2025/04/esp32-s3-sparkbot/
- firmware: [esp_sparkbot (gitee esp-friends)](https://gitee.com/esp-friends/esp_sparkbot)
- firmware: [xiaozhi board espressif/esp-sparkbot](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/espressif/esp-sparkbot)
- firmware: [esp_sparkbot BSP component](https://components.espressif.com/components/espressif2022/esp_sparkbot)
- sources: [docs.espressif.com](https://docs.espressif.com/projects/esp-board-manager/en/latest/references/boards/esp_sparkbot.html)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- 1.3" 240x240 LCD; OV2640 camera on a fold-out arm on top ([dev blog](https://developer.espressif.com/blog/2025/04/esp32-s3-sparkbot/)); USB-C; about 100 x 90 x 40 mm (estimate from a retailer listing); hardware design on [oshwhub](https://oshwhub.com/esp-college/esp-sparkbot)
- inputs: touch: ESP32-S3 touch pads (Espressif) - capacitive keys on top and sides via FPC; button: BOOT GPIO0; imu: BMI270 (Bosch Sensortec) - 0x68
- battery: LiPo 3.7 V (dev blog: 2000 mAh; oshwhub: small cell, low capacity listed as known issue)

## Confidence

medium - Module, ES8311, OV2640, mic, speaker, BMI270 from the oshwhub page/BOM text and the Espressif blog; schematic not read. Amp, charger, DC-DC parts and battery capacity unconfirmed (blog 2000 mAh vs oshwhub 'small'). esp_friends_boards definition lists audio as internal ADC / codec 'none', contradicting ES8311 in xiaozhi and the README (maybe a different revision). Census hint camera=false is wrong: xiaozhi enables OV2640.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden recorded from the emulator; they reached 3 of 4 modelled parts, not bmi270 ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
