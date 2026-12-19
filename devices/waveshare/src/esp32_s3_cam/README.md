# Waveshare ESP32-S3-CAM

Emulated as `esp32-s3-cam` (no LCD) and, with Waveshare's add-on LCD modules,
`esp32-s3-cam-lcd-1.83`, `-lcd-2`, `-lcd-2.8` and `-lcd-3.5`. Parts on pins and wiring:
[mod.rs](mod.rs); description and looks: [device.toml](device.toml); official firmware:
[firmware.toml](firmware.toml). The CH32V003 expander holds the resets, the amplifier, the LED
and the backlight's PWM. V1 and V1.1 differ only in RF, camera and charging details (docs).

## Summary

- SoC: ESP32-S3R8, 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: none
- Display options: 1.83" 240x284 (ST7789, SPI); 2.0" 240x320 (ST7789, SPI); 2.8" 240x320 (ST7789,
  SPI); 3.5" 320x480 (ST7796, SPI)
- Audio: ES8311 + ES7210 + NS4150B; mics: 2 x analog MEMS; duplex full, echo reference
  board-loopback (ES7210 MIC3 from the codec's output, per the schematic; wired in the model)
- Camera: OV5640 / OV3660 / GC2145 / GC0308 (per SKU)

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| display (alt) | [ST7789](../../../../crates/chips/src/display/st7789) |  |
| display (alt) | [ST7796](../../../../crates/chips/src/display/st7796) |  |
| camera | [OV5640](../../../../crates/chips/src/camera/ov5640) | DVP |
| camera (alt) | [OV3660](../../../../crates/chips/src/camera/ov3660) | DVP |
| camera (alt) | [GC2145](../../../../crates/chips/src/camera/gc2145) | DVP |
| camera (alt) | [GC0308](../../../../crates/chips/src/camera/gc0308) | DVP |
| power | [ETA6098](../../../../crates/chips/src/power/eta6098) | none |
| ioexp | [CH32V003 (Waveshare expander firmware)](../../../../crates/chips/src/io_expander/ch32v003) | I2C |

Other parts: XM25QH128DHIQT (16 MB SPI flash)

## Links

- product: https://www.waveshare.com/esp32-s3-cam-ov5640.htm
- product: https://www.waveshare.net/shop/ESP32-S3-CAM-OV5640.htm
- wiki: https://docs.waveshare.com/ESP32-S3-CAM-OVxxxx
- schematic: https://files.waveshare.com/wiki/ESP32-S3-CAM-OVxxxx/ESP32-S3-CAM-OVxxxx_Rev1.1.pdf
- schematic: https://files.waveshare.com/wiki/ESP32-S3-CAM-OVxxxx/ESP32-S3-CAM-XXXX-schematic.pdf
- firmware: [Waveshare demos (ESP-IDF/Arduino)](https://github.com/waveshareteam/ESP32-S3-CAM-OVxxxx)
- firmware: [Waveshare ESP-IDF BSP esp32_s3_cam_ovxxxx](https://github.com/waveshareteam/waveshare-ESP32-components/tree/master/bsp/esp32_s3_cam_ovxxxx)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-s3-cam)
- sources: [docs.waveshare.com](https://docs.waveshare.com/ESP32-S3-CAM-OVxxxx/Resources-And-Documents)

## Looks

- bare board 37 x 37 mm, 4 holes on 32.6 x 32.6 mm; BOOT and PWR buttons and USB-C on the bottom
  edge, microSD and camera FPC on top; [dimensions](https://docs.waveshare.com/ESP32-S3-CAM-OVxxxx#dimensions)
- inputs: BOOT button (GPIO0); PWR button (needs EXIO5 BAT_EN); touch of an attached LCD (TP_INT
  GPIO9)
- battery: MX1.25 2-pin 3.7 V Li-po header
- ports and extras: ceramic antenna + IPEX (resistor select); TF card (SDMMC 1-bit); SH1.0 I2C and
  UART headers; USB-C (no USB-UART bridge on the schematic, so ESP32-S3 native USB)

## Known discrepancies

- xiaozhi v2.6.0 writes the backlight's PWM as the complement of its brightness
  (`esp32-s3-cam-xxxx.cc` L58-63), so its screens are dim. On the board the PWM is the brightness
  (Waveshare's BSP; the board feeds EXIO_PWM1 to LCD_BL, and the
  [2" module's schematic](https://files.waveshare.com/wiki/2inch-Capacitive-Touch-LCD/2inch_Capacitive_Touch_LCD-Schematic.pdf)
  switches the LED's cathode with an NPN, lit when high), so this is xiaozhi's bug.
- Not modelled: the camera kits other than the OV5640's (OV3660, GC2145, GC0308), the PWR key's
  latch and the microSD card (SDMMC).

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 9 proofs on 5 of 5 devices ([firmware.toml](firmware.toml)), 5 with console checks, 8 with a golden (recorded here); they reached 9 of 10 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 2 guesses marked in the code.
