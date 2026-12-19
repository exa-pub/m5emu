# Labplus mPython V3

ESP32-S3 board with a 1.47" 320x172 IPS LCD (JD9853 per xiaozhi README (driven with the ST7789 driver); Labplus docs say ST7789, SPI) display; audio: ES8388 + NS4150.

Research records: `labplus-mpython-v3` (fit good). Emulated as `--device mpython-v3` ([mod.rs](mod.rs), [device.toml](device.toml)): the
JD9853 glass (landscape, its backlight on GPIO 33), the ES8388, the QMI8658, keys A and B and the
three WS2812B, on the ESP-PSRAM64H's quad PSRAM. xiaozhi v2.6.0's release image of this board is
built for xiaozhi's default octal PSRAM (the board's `config.json` adds nothing) and aborts in
`octal_psram` ("PSRAM chip is not connected, or wrong PSRAM line mode") on the board, in m5emu
as on the board; Labplus publishes no other image (its mPython app flashes xiaozhi on Windows).
Proven with that release's own source built for quad PSRAM, as the board's xiaozhi README asks
(`scripts/xiaozhi/build.sh`, the `build` entry in [firmware.toml](firmware.toml)): it boots to the
Wi-Fi configuration screen and plays its prompt; key A starts the audio test.

Known discrepancies: the MMC5603NJ, the LTR-308ALS, the touch pads, the sound trigger and the
buzzer are not modelled; the QMI8658's address (0x6B for AD0 low) follows SensorLib's naming;
the places on the board other than the drawing's dimensions are read off a photo; the glass is taken
to show true colours without INVON, which xiaozhi leaves off.

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; 16 MB flash, 8 MB quad PSRAM (an ESP-PSRAM64H on the schematic, 掌控板V3原理图.pdf sheet 2). flash GD25Q128ES1G (GigaDevice); xiaozhi README and Labplus MicroPython port both configure quad PSRAM (upstream config.json has no override, so a stock xiaozhi build would select octal)
- Display: 1.47" 320x172 IPS LCD (JD9853 per xiaozhi README (driven with the ST7789 driver); Labplus docs say ST7789, SPI)
- Audio: ES8388 + NS4150 (the schematic V1.0 has an NS4152, CTRL tied high); mics: 2 x CDX4013-C1C2-423 (-38 dB) per the parameter page, BM4013SMD-2A42-C on the schematic; duplex full, echo reference software-only

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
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
- schematic: https://mpython-esp32s3-doc.readthedocs.io/zh-cn/latest/1_hardware/1_2_Technical_parameters.html (掌控板V3原理图.pdf, V1.0 2025-03-01)
- drawing: https://mpython-esp32s3-doc.readthedocs.io/zh-cn/latest/1_hardware/1_4_Structural_dimensions.html
- firmware: [xiaozhi board labplus/mpython-v3](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/labplus/mpython-v3)
- firmware: [Labplus MicroPython firmware (port/boards/mpython_pro)](https://github.com/labplus-cn/mpython_esp32s3)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- inputs: A button (IO0); B button (IO46); reset; 6 capacitive touch pads P Y T H O N; QMI8658C IMU; MMC5603NJ magnetometer; LTR-308ALS light sensor

## Confidence

medium - Vendor tech-parameter page names 16 MB GD25Q128, 8 MB PSRAM, ES8388, NS4150, dual CDX4013 mics, 1 W speaker, ST7789 1.47" 320x172. Display controller conflicts (README: JD9853). Quad PSRAM from README + MicroPython sdkconfig, not a datasheet. Module/package, mic maker, speaker impedance and schematic not verified (OSHWA-certified, schematic not located).

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden recorded from the emulator; they reached 2 of 3 modelled parts, not qmi8658 ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
