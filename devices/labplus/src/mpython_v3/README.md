# Labplus mPython V3

ESP32-S3 board with a 1.47" 320x172 IPS LCD (JD9853 per xiaozhi README (driven with the ST7789 driver); Labplus docs say ST7789, SPI) display; audio: ES8388 + NS4150.

Research records: `labplus-mpython-v3` (fit good). Not emulated yet.

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; 16 MB flash, 8 MB quad PSRAM. flash GD25Q128ES1G (GigaDevice); xiaozhi README and Labplus MicroPython port both configure quad PSRAM (upstream config.json has no override, so a stock xiaozhi build would select octal)
- Display: 1.47" 320x172 IPS LCD (JD9853 per xiaozhi README (driven with the ST7789 driver); Labplus docs say ST7789, SPI)
- Audio: ES8388 + NS4150; mics: 2 x CDX4013-C1C2-423 (-38 dB); duplex full, echo reference software-only

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/chips/src/soc/esp32_s3) |  |
| codec | [ES8388](../../../../crates/chips/src/audio/es8388) | I2C + I2S |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| mic | [CDX4013](../../../../crates/chips/src/audio/cdx4013) | analog |
| display | [JD9853](../../../../crates/chips/src/display/jd9853) | SPI |
| display (alt) | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| imu | [QMI8658](../../../../crates/chips/src/motion/qmi8658) | I2C |
| imu | [MMC5603](../../../../crates/chips/src/motion/mmc5603) | I2C |
| sensor | [LTR-308ALS](../../../../crates/chips/src/sensor/ltr_308als) | I2C |

Other parts: GD25Q128ES1G (16 MB flash); RGB LED x3 (status LEDs); buzzer (IO21 per xiaozhi README)

## Links

- product: https://www.mpython.cn
- wiki: https://mpython-esp32s3-doc.readthedocs.io/zh-cn/latest/1_hardware/1_2_Technical_parameters.html
- wiki: https://certification.oshwa.org/cn000020.html
- pinout: https://mpython-esp32s3-doc.readthedocs.io/zh-cn/latest/1_hardware/1_3_IO.html
- firmware: [xiaozhi board labplus/mpython-v3](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/labplus/mpython-v3)
- firmware: [Labplus MicroPython firmware (port/boards/mpython_pro)](https://github.com/labplus-cn/mpython_esp32s3)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- inputs: A button (IO0); B button (IO46); reset; 6 capacitive touch pads P Y T H O N; QMI8658C IMU; MMC5603NJ magnetometer; LTR-308ALS light sensor

## Confidence

medium - Vendor tech-parameter page names 16 MB GD25Q128, 8 MB PSRAM, ES8388, NS4150, dual CDX4013 mics, 1 W speaker, ST7789 1.47" 320x172. Display controller conflicts (README: JD9853). Quad PSRAM from README + MicroPython sdkconfig, not a datasheet. Module/package, mic maker, speaker impedance and schematic not verified (OSHWA-certified, schematic not located).
