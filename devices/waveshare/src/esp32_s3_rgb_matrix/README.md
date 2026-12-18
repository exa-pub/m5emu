# Waveshare ESP32-S3-RGB-Matrix

ESP32-S3 board with a 64x64 (xiaozhi default; external panel) LED matrix driver (FM6126A (panel shift driver, per xiaozhi config), HUB75) display; audio: ES8311 + ES7210 + NS4150B.

Research records: `waveshare-esp32-s3-rgb-matrix` (fit ideal). Not emulated: its HUB75 panel is driven by the ESP32-S3's
LCD_CAM in i80 mode from a circular GDMA descriptor chain, which the S3 model does not run (its
LCD DMA takes linear chains), and there is no model of a HUB75 matrix with an FM6126A shift driver
to receive it; the board's ESP32-S3-WROOM-2 carries octal flash. The panel's size also depends on
the firmware (xiaozhi assumes 64 × 64, the IDF demo 64 × 128, the WLED images 64 × 32 and 96 × 48).
Its pins are known (xiaozhi's config.h: R1 4, G1 5, B1 6, R2 7, G2 15, B2 16, A..E 18, 8, 3, 42,
9, CLK 41, LAT 40, OE 2; I2S MCLK 12, BCLK 43, WS 38, DIN 39, DOUT 21, PA 11; I2C 47 / 48 with the
ES8311, ES7210, PCF85063, SHTC3 and QMI8658).

## Summary

- SoC: ESP32-S3, in ESP32-S3-WROOM-2-N32R16V, 2 cores at 240 MHz; 32 MB flash, 16 MB octal PSRAM
- Display: 64x64 (xiaozhi default; external panel) LED matrix driver (FM6126A (panel shift driver, per xiaozhi config), HUB75)
- Audio: ES8311 + ES7210 + NS4150B; mics: 2 x analog MEMS; duplex full, echo reference board-loopback

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| display | [FM6126A](../../../../crates/chips/src/display/fm6126a) | HUB75 |
| rtc | [PCF85063A](../../../../crates/chips/src/rtc/pcf85063a) | I2C |
| sensor | [SHTC3](../../../../crates/chips/src/sensor/shtc3) | I2C |
| imu | [QMI8658](../../../../crates/chips/src/motion/qmi8658) | I2C |

Other parts: TF-07F (microSD (TF) slot)

## Links

- firmware to test with: [firmware.toml](firmware.toml)
- product: https://www.waveshare.com/esp32-s3-rgb-matrix.htm
- wiki: https://docs.waveshare.com/ESP32-S3-RGB-Matrix
- schematic: https://raw.githubusercontent.com/waveshareteam/ESP32-S3-RGB-Matrix/main/hardware/schematics/ESP32-S3-RGB-Matrix-Schematics.pdf
- pinout: https://raw.githubusercontent.com/waveshareteam/ESP32-S3-RGB-Matrix/main/hardware/dimensions/ESP32-S3-RGB-Matrix-2D.pdf
- firmware: [Waveshare demos and factory firmware](https://github.com/waveshareteam/ESP32-S3-RGB-Matrix)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-s3-rgb-matrix)
- sources: [docs.waveshare.com](https://docs.waveshare.com/ESP32-S3-RGB-Matrix/Resources-And-Documents)

## Looks

- bare HUB75 driver board; [dimensions](https://docs.waveshare.com/ESP32-S3-RGB-Matrix#dimensions); mechanical: [2D PDF](https://github.com/waveshareteam/ESP32-S3-RGB-Matrix/blob/main/hardware/dimensions/ESP32-S3-RGB-Matrix-2D.pdf)
- inputs: BOOT button; RESET button; IMU QMI8658 (QST)
- battery: none (SH1.0 RTC backup battery header only)
- ports and extras: HUB75 output; 5 V power outputs for up to six 64x64 panels (5 V / 10 A input)

## Confidence

high - Schematic read. Not an onboard LED matrix and no WS2812B: it is a HUB75 driver board for external Waveshare RGB matrix panels (64x64, 64x32, 80x40, 96x48; up to 6x 64x64 cascaded), panel not included. xiaozhi config assumes one 64x64 panel, two-scan wiring, FM6126A shift driver; real panel ICs depend on the panel bought. Module WROOM-2-N32R16V: 32 MB octal flash, 16 MB octal PSRAM, 1.8 V flash/PSRAM. Mic part unlabeled. No battery charger.
