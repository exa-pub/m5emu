# DFRobot UNIHIKER K10 (行空板 K10)

ESP32-S3 learning board with a 2.8" 240x320 TFT LCD (ILI9341, SPI), a camera and sensors.

Emulated as `--device unihiker-k10` ([mod.rs](mod.rs), [device.toml](device.toml)): panel, XL9535
with backlight, camera reset and keys A and B, ES7243E, NS4168, GC2145, SC7A20H, LTR-303ALS,
AHT20, three WS2812, microSD and BOOT. Firmware: [firmware.toml](firmware.toml); the factory
programme is restored only through
[Mind+](https://www.unihiker.com/wiki/K10/GettingStarted/gettingstarted_mindplus/#factory-programme)
(no standalone image published).

## Summary

- SoC: ESP32-S3, in ESP32-S3 N16R8 (wiki), 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Audio: ES7243E + NS4168; mics: 2 x analog MEMS; duplex full, echo reference none (the
  schematic, sheet 6, puts a microphone on each ES7243E input: U10 on AINL, U9 on AINR; xiaozhi's
  AUDIO_INPUT_REFERENCE reads the second microphone as its reference)

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES7243E](../../../../crates/chips/src/audio/es7243e) | I2C + I2S |
| amp | [NS4168](../../../../crates/chips/src/audio/ns4168) | I2S |
| display | [ILI9341](../../../../crates/chips/src/display/ili9341) | SPI |
| camera | [GC2145](../../../../crates/chips/src/camera/gc2145) | DVP |
| ioexp | [XL9535](../../../../crates/chips/src/io_expander/xl9535) | I2C |
| sensor | [AHT20](../../../../crates/chips/src/sensor/aht20) | I2C |
| sensor | [LTR-303ALS](../../../../crates/chips/src/sensor/ltr_303als) | I2C |
| imu | [SC7A20](../../../../crates/chips/src/motion/sc7a20) | I2C |

Other parts: WS2812 x3 (RGB LEDs); TF card slot

## Links

- product: https://www.dfrobot.com/product-2904.html
- wiki: https://wiki.dfrobot.com/dfr0992-en/
- schematic: https://dfimg.dfrobot.com/wiki/24709/DFR0992-EN_unihiker-k10_schematics_V1.0.pdf
- sources: [DFRobot UNIHIKER K10 Arduino framework](https://github.com/DFRobot/framework-arduinounihiker),
  [xiaozhi board dfrobot/df-k10](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/dfrobot/df-k10),
  [Meta muse-gadget-sdk](https://github.com/facebookincubator/muse-gadget-sdk/blob/main/esp32/devices/dfrobot-unihiker-k10.md),
  [MicroPythonOS unihiker_k10.py](https://github.com/MicroPythonOS/MicroPythonOS/blob/main/internal_filesystem/lib/mpos/board/unihiker_k10.py)

## Looks

- board 51.6 x 83 mm; keys A, B (through the expander), RST, BOOT; 2 mics, 2 W speaker, 3 WS2812
  ([wiki](https://wiki.dfrobot.com/dfr0992-en/))
- ports: USB-C, PH2.0 battery, 2x PH2.0-3P GPIO, PH2.0-4P I2C, self-ejecting microSD, edge
  connector; 3D: [STP zip](https://dfimg.dfrobot.com/wiki/24709/DFR0992-EN_unihiker-k10_stpfile_V1.0.zip)
- battery: PH2.0 battery input 3.0-4.5 V (LiPo or 3x AA/AAA); none built in

## Known discrepancies

- The glass is taken to have its gate lines reversed (both xiaozhi and DFRobot's library set
  MADCTL.MY alone for an upright picture).
- The NS4168 is taken to play the left slot.
- The library's amplifier gain switch on the expander is not modelled.
- The expander's interrupt is taken not to reach the SoC.
- The I2S clock pins differ between the sources and are not modelled.
- The looks are estimated from product photos (where keys A and B sit is a guess).
- The microphone part is unverified.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 0 with console checks, 1 with a golden (recorded here); they reached 4 of 8 modelled parts, not aht20, ltr_303als, sc7a20, sdcard ([coverage](../../../../docs/coverage.json)).
- E3: 4 unit tests.
- E1: 1 guess marked in the code.
