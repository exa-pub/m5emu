# LCKFB SZPI ESP32-S3 (立创·实战派)

ESP32-S3 board with a 2.0" 320x240 IPS LCD (ST7789, SPI) display; audio: ES8311 + ES7210 + NS4150B; camera: GC0308.

Research records: `lckfb-szpi-esp32s3` (fit ideal). Emulated as `--device szpi-esp32s3` ([mod.rs](mod.rs), [device.toml](device.toml)): the ST7789
(selected through the PCA9557's P0), the FT6336 touch panel, the ES8311 with the NS4150B on the
expander's P1, the ES7210, the GC0308 on the DVP port (powered through P2), the QMI8658 and BOOT.
Proven with xiaozhi v2.6.0 (`lckfb-lichuang-dev`): it boots to the Wi-Fi configuration screen
and plays its prompt, the camera answers and streams frames, BOOT starts the audio test.

Known discrepancies: the QMI8658's address (0x6A) is not in the board code; the glass's mounting
is what xiaozhi's swap and mirror imply; the microSD slot, USB hub and UART bridge are not
modelled; the shell's sizes are read off a photo and the BOOT key's place is a guess.

## Summary

- SoC: ESP32-S3, in ESP32-S3-WROOM-1-N16R8, 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: 2.0" 320x240 IPS LCD (ST7789, SPI); touch FT6336 (FocalTech), I2C, driven with esp_lcd_touch_ft5x06
- Audio: ES8311 + ES7210 + NS4150B; mics: 2 x ZTS6216; duplex full, echo reference board-loopback (unverified: ES7210 MIC3 as xiaozhi's AUDIO_INPUT_REFERENCE and BoxAudioCodec read it, no schematic read; wired in the model)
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

Other parts: CH334F (USB 2.0 hub); CH340K (USB-UART (2 Mbps)); TF card slot (1-bit SD mode)

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- wiki: https://wiki.lckfb.com/zh-hans/szpi-esp32s3/
- wiki: https://wiki.lckfb.com/zh-hans/szpi-esp32s3/beginner/camera.html
- schematic: https://oshwhub.com/li-chuang-kai-fa-ban/li-chuang-shi-zhan-pai-esp32-s3-kai-fa-ban
- firmware: [xiaozhi board lckfb/szpi-esp32s3](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/lckfb/szpi-esp32s3)
- firmware: [LCKFB xiaozhi flashing guide](https://wiki.lckfb.com/zh-hans/szpi-esp32s3/xiaozhi-ai.html)
- firmware: [LCKFB ESP-IDF tutorial examples](https://wiki.lckfb.com/zh-hans/szpi-esp32s3/open-source-software/)
- firmware: [ESPHome community YAML (RealDeco Lichuang_s3_cam)](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Under_Development/Modular/Lichuang_s3_cam.yaml)

## Looks

- inputs: BOOT/user button (IO0); reset button; capacitive touch; QMI8658 IMU

## Confidence

high - Vendor wiki spec table names module N16R8, ES8311+ES7210, NS4150B, ZTS6216 x2, 1 W speaker, ST7789, FT6336, QMI8658, SY8088, CH334F/CH340K; camera chapter names GC0308. PCA9557 pin roles are from xiaozhi code. Speaker impedance unverified. Census codec hint lists only ES8311; ES7210 is also present.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden recorded from the emulator; they reached 6 of 8 modelled parts, not ns4150b, qmi8658 ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
