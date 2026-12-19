# DFRobot UNIHIKER K10 (行空板 K10)

ESP32-S3 board with a 2.8" 240x320 TFT LCD (ILI9341, SPI) display; audio: ES7243E + NS4168; camera: GC2145.

Research records: `dfrobot-df-k10` (fit ideal). Emulated as `--device unihiker-k10`
([mod.rs](mod.rs), [device.toml](device.toml)): panel, XL9535 with backlight, camera reset and
keys A and B, ES7243E, NS4168, GC2145, SC7A20H, LTR-303ALS, AHT20, three WS2812, microSD and BOOT.
Proven with xiaozhi v2.6.0 (`dfrobot-df-k10`): it boots to its WiFi configuration screen, the
LEDs light, and holding key A raises the volume.

Known discrepancies: the glass is taken to have its gate lines reversed (both xiaozhi and
DFRobot's library set MADCTL.MY alone for an upright picture); the NS4168 is taken to play the
left slot; the library's amplifier gain switch on the expander is not modelled; the expander's
interrupt is taken not to reach the SoC; the I2S clock pins differ between the sources and are
not modelled; the looks are estimated from product photos (where keys A and B sit is a guess).

## Summary

- SoC: ESP32-S3, in ESP32-S3 N16R8 (wiki), 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: 2.8" 240x320 TFT LCD (ILI9341, SPI)
- Audio: ES7243E + NS4168; mics: 2 x analog MEMS; duplex full, echo reference none (the schematic, sheet 6, puts a microphone on each ES7243E input: U10 on AINL, U9 on AINR; xiaozhi's AUDIO_INPUT_REFERENCE reads the second microphone as its reference)
- Camera: GC2145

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

Other parts: WS2812 x3 (RGB LEDs); TF card slot (SD card)

## Links

- product: https://www.dfrobot.com/product-2904.html
- wiki: https://wiki.dfrobot.com/dfr0992-en/
- schematic: https://dfimg.dfrobot.com/wiki/24709/DFR0992-EN_unihiker-k10_schematics_V1.0.pdf
- firmware: [DFRobot UNIHIKER K10 Arduino framework](https://github.com/DFRobot/framework-arduinounihiker)
- firmware: [xiaozhi board dfrobot/df-k10](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/dfrobot/df-k10)
- sources: [muse-gadget-sdk: devices/dfrobot-unihiker-k10.md](https://github.com/facebookincubator/muse-gadget-sdk/blob/main/esp32/devices/dfrobot-unihiker-k10.md), [MicroPythonOS: board/unihiker_k10.py](https://github.com/MicroPythonOS/MicroPythonOS/blob/main/internal_filesystem/lib/mpos/board/unihiker_k10.py)
- firmware: [Factory programme (via Mind+)](https://www.unihiker.com/wiki/K10/GettingStarted/gettingstarted_mindplus/#factory-programme) (factory; restored only through Mind+; no standalone image published)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- board 51.6 x 83 mm; 2.8" 240x320 screen; GC2145 camera; buttons A, B, RST, BOOT; 2 mics, 2 W speaker, 3 WS2812 ([wiki](https://wiki.dfrobot.com/dfr0992-en/))
- ports: USB-C, PH2.0 battery, 2x PH2.0-3P GPIO, PH2.0-4P I2C, self-ejecting microSD, edge connector; 3D: [STP zip](https://dfimg.dfrobot.com/wiki/24709/DFR0992-EN_unihiker-k10_stpfile_V1.0.zip)
- inputs: buttons A and B (via expander), RST, BOOT; accelerometer SC7A20H
- battery: PH2.0 battery input 3.0-4.5 V (LiPo or 3x AA/AAA); none built in

## Confidence

medium - SoC, display, camera, sensors from the DFRobot wiki; ADC from xiaozhi code. Amp NS4168 and expander XL9535 from third-party ports (Meta muse SDK, MicroPythonOS), not DFRobot. Mic part and reference wiring unknown; schematic PDF text not parseable. Update: raw text fragments of the DFRobot schematic V1.0 (saved in src/group-3/dfrobot-df-k10/) confirm ES7243E (U8), NS4168 (U11), XL9535QF24 and the GC2145 camera; mic part and what feeds AINR (2nd mic or speaker loopback) still unverified.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 0 with console checks, 1 with a golden recorded from the emulator; they reached 4 of 8 modelled parts, not aht20, ltr_303als, sc7a20, sdcard ([coverage](../../../../docs/coverage.json)).
- E3: 4 unit tests.
- E1: 1 guess marked in the code.
