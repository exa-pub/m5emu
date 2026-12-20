# LCKFB SZPI ESP32-S3 (立创·实战派)

LCSC's ESP32-S3 learning board with a 2.0" 320x240 touch IPS LCD (ST7789, SPI), a GC0308 camera
and an IMU; audio: ES8311 + ES7210 + NS4150B, a 1 W speaker. Its design is repeated by several
xiaozhi boards.

Emulated as `--device szpi-esp32s3` ([mod.rs](mod.rs), [device.toml](device.toml)): the ST7789
(selected through the PCA9557's P0), the FT6336 touch panel, the ES8311 with the NS4150B on the
expander's P1, the ES7210, the GC0308 on the DVP port (powered through P2), the QMI8658 and BOOT.
Firmware: [firmware.toml](firmware.toml). The PCA9557's pin roles are from xiaozhi's code.

## Summary

- SoC: ESP32-S3, in ESP32-S3-WROOM-1-N16R8, 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: 2.0" 320x240 IPS LCD (ST7789, SPI); touch FT6336 (FocalTech), I2C, driven with
  esp_lcd_touch_ft5x06
- Audio: ES8311 + ES7210 + NS4150B; mics: 2 x ZTS6216; duplex full, echo reference board-loopback
  (unverified: ES7210 MIC3 as xiaozhi's AUDIO_INPUT_REFERENCE and BoxAudioCodec read it, no
  schematic read; wired in the model)
- Camera: GC0308

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| mic | [ZTS6216](../../../../crates/chips/src/audio/zts6216) | analog |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| touch | [FT6336](../../../../crates/chips/src/touch/ft6336u) | I2C |
| touch (alt) | [FT5x06](../../../../crates/chips/src/touch/ft5x06) | I2C |
| camera | [GC0308](../../../../crates/chips/src/camera/gc0308) | DVP |
| ioexp | [PCA9557](../../../../crates/chips/src/io_expander/pca9557) | I2C |
| imu | [QMI8658](../../../../crates/chips/src/motion/qmi8658) | I2C |

Other parts: CH334F (USB 2.0 hub); CH340K (USB-UART, 2 Mbps); SY8088; TF card slot (1-bit SD)

## Links

- wiki: https://wiki.lckfb.com/zh-hans/szpi-esp32s3/
- wiki: https://wiki.lckfb.com/zh-hans/szpi-esp32s3/beginner/camera.html
- schematic: https://oshwhub.com/li-chuang-kai-fa-ban/li-chuang-shi-zhan-pai-esp32-s3-kai-fa-ban
- sources: [xiaozhi board lckfb/szpi-esp32s3](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/lckfb/szpi-esp32s3),
  [LCKFB xiaozhi flashing guide](https://wiki.lckfb.com/zh-hans/szpi-esp32s3/xiaozhi-ai.html),
  [LCKFB ESP-IDF tutorial examples](https://wiki.lckfb.com/zh-hans/szpi-esp32s3/open-source-software/),
  [RealDeco ESPHome Lichuang_s3_cam.yaml](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Under_Development/Modular/Lichuang_s3_cam.yaml)

## Looks

- inputs: BOOT and user key (IO0); reset; touch; QMI8658 IMU

## Known discrepancies

- The QMI8658's address (0x6A) is not in the board code.
- The glass's mounting is what xiaozhi's swap and mirror imply.
- The microSD slot, USB hub and UART bridge are not modelled.
- The shell's sizes are read off a photo and the BOOT key's place is a guess.
- The speaker's impedance is unverified.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden (recorded here); they reached 6 of 8 modelled parts, not ns4150b, qmi8658 ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
