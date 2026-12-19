# M5Stack Basic, Gray, M5GO, Fire

The first-generation Core (`core-basic`, `core-gray`, `m5go`, `fire`): an ESP32-D0WDQ6 with 16 MB
flash (Fire adds PSRAM), a 2.0" 320x240 ILI9342C on VSPI shared with the microSD slot, three keys
under the screen, a speaker on the DAC pin through an amplifier, and an IP5306 for the battery.
Gray adds an IMU; M5GO and Fire add ten SK6812 LEDs in the base and an analog microphone.

- Product pages: <https://docs.m5stack.com/en/core/basic>, <https://docs.m5stack.com/en/core/gray>,
  <https://docs.m5stack.com/en/core/m5go>, <https://docs.m5stack.com/en/core/fire>
- Description and looks: [device.toml](device.toml); official firmware: [firmware.toml](firmware.toml)
- Parts on pins and wiring: [mod.rs](mod.rs) (pin table at its top)

Not in the device research (which covers voice-capable boards).

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32](../../../../crates/soc/esp32/README.md) | |
| display | [ILI9342C](../../../../crates/chips/src/display/ili9342c/README.md) | SPI (VSPI) |
| power | [IP5306](../../../../crates/chips/src/power/ip5306/README.md) | I2C 0x75 |
| imu | [MPU6886](../../../../crates/chips/src/motion/mpu6886/README.md) (Gray, M5GO, Fire) | I2C 0x68 |
| storage | [microSD](../../../../crates/chips/src/storage/sdcard/README.md) | SPI, CS G4 |
| led | [SK6812](../../../../crates/chips/src/led/sk6812/README.md) x10 (M5GO, Fire) | G15 |

## Links

- firmware: [M5Unified](https://github.com/m5stack/M5Unified), [M5GFX](https://github.com/m5stack/M5GFX), [M5Stack (legacy Arduino library)](https://github.com/m5stack/M5Stack)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- Basic 54.0 x 54.0 x 17.0 mm, 49.5 g; Gray 54.0 x 54.0 x 17.0 mm, 47.7 g; M5GO 54.0 x 54.0 x 21.0 mm, 56.4 g; Fire 54.0 x 54.0 x 28.6 mm, 62.6 g ([Basic](https://docs.m5stack.com/en/core/basic), [Fire](https://docs.m5stack.com/en/core/fire))
- ports: USB-C, Grove Port A (HY2.0-4P), microSD; M5GO/Fire base adds Port B, Port C and ten SK6812 LEDs in two side bars
- 3D models: [Core STL](https://github.com/m5stack/M5_Hardware/tree/master/Products/K001/Structures), [Basic v2.7 shell parts STL](https://github.com/m5stack/M5_Hardware/tree/master/Products/K001-V27_Basic_v2.7/Structures), [M5GO STL](https://github.com/m5stack/M5_Hardware/tree/master/Products/K006-V27_M5GO_IoT_Kit_v2.7/Structures), [Fire STL](https://github.com/m5stack/M5_Hardware/tree/master/Products/K007-V27_Fire_v2.7/Structures); [size drawing](https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/products/core/BASIC%20v2.6/module%20size.jpg)

Keys A, B, C under the screen (G39, G38, G37); red power key on the left side, handled by the IP5306 (click on, double click off).

## Known discrepancies

- The analog microphone of M5GO and Fire is not modelled.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 9 proofs on 4 of 4 devices ([firmware.toml](firmware.toml)), 0 with console checks, 9 with a golden (recorded here); they reached 5 of 5 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 4 unit tests.
