# M5Stack AtomS3 / AtomS3 Lite / AtomS3R

`atoms3`, `atoms3-lite` and `atoms3r`: the 24 × 24 mm ESP32-S3 Atom controllers on their own,
without a base. With the Atomic Echo Base under them they are
[atoms3_echo_base](../atoms3_echo_base) and [atoms3r_echo_base](../atoms3r_echo_base).

- Product pages: <https://docs.m5stack.com/en/core/AtomS3>,
  <https://docs.m5stack.com/en/core/AtomS3-Lite>, <https://docs.m5stack.com/en/core/AtomS3R>
- Description and looks: [device.toml](device.toml); official firmware: [firmware.toml](firmware.toml)
- Parts on pins and wiring: [mod.rs](mod.rs) (from the schematics, M5GFX's board data and
  M5Unified's pin tables)

Emulated: the AtomS3 UserDemo v0.1 boots to its WiFi scan page and pages on the screen key; the
AtomS3R User Demo v0.3 detects an AtomS3R, runs its start-up animation and its demo on the
ST7735S with the LP5562 lighting the backlight; UIFlow2.0 v2.5.5 for the AtomS3 Lite boots to
the MicroPython REPL on its USB CDC port, lights the WS2812C and reads the key.

## Summary

- AtomS3: ESP32-S3FN8 (8 MB flash in the package, no PSRAM); 0.85" 128 × 128 IPS LCD (GC9107,
  SPI), the whole glass is a key (G41); MPU6886 on G38/G39; IR LED on G4
- AtomS3 Lite: ESP32-S3FN8; no display; a key (G41) with a WS2812C RGB LED under it (G35); IR LED
  on G4
- AtomS3R: ESP32-S3-PICO-1-N8R8 (8 MB flash, 8 MB octal PSRAM); 0.85" 128 × 128 IPS LCD
  (ST7735S on the current V1B, GC9107 on earlier units); BMI270 + BMM150 and an LP5562
  (backlight, RGB LED) on the system I2C G45/G0; IR LED on G47
- All: Grove port A on G2/G1, a 2.54 mm header on the back (G5-G8, G38, G39), USB-C to the S3's
  own USB

## Parts

| Function | Part | Bus | Device |
| --- | --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) | | all |
| display | [GC9107](../../../../crates/chips/src/display/gc9107) | SPI | atoms3, atoms3r (early) |
| display | [ST7735S](../../../../crates/chips/src/display/st7735s) | SPI | atoms3r |
| imu | [MPU6886](../../../../crates/chips/src/motion/mpu6886) | I2C 0x68 | atoms3 |
| imu | [BMI270](../../../../crates/chips/src/motion/bmi270) | I2C 0x68 | atoms3r |
| mag | [BMM150](../../../../crates/chips/src/motion/bmm150) | BMI270 aux 0x10 | atoms3r |
| led | [LP5562](../../../../crates/chips/src/led/lp5562) | I2C 0x30 | atoms3r |
| led | [WS2812C](../../../../crates/chips/src/led/sk6812) | one wire G35 | atoms3-lite |

## Links

- schematics: [AtomS3](https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/472/Sch_M5_AtomS3_v1.0.pdf),
  [AtomS3 Lite](https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/471/Sch_M5_AtomS3_v1.0.pdf),
  [AtomS3R](https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1182/Sch_M5_AtomS3R_v0.4.1.pdf)
- [M5Unified](https://github.com/m5stack/M5Unified) (`_pin_table_i2c_ex_in`, `_pin_table_other0`),
  [M5GFX board detection](https://github.com/m5stack/M5GFX/blob/master/src/board_detect/m5/esp32s3.inl)
- [UIFlow2](https://github.com/m5stack/uiflow-micropython), [M5Burner](https://docs.m5stack.com/en/download)
- 3D models: [M5_Hardware](https://github.com/m5stack/M5_Hardware/tree/master/Products)

## Looks

24.0 × 24.0 × 12.9 mm (AtomS3, AtomS3R), 24.0 × 24.0 × 9.5 mm (Lite); a dark grey body with the
glass on top (AtomS3, AtomS3R), a white body with a large key cap (Lite); USB-C on one side, the
Grove port on the bottom edge, the reset key on the other side.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 5 proofs on 3 of 3 devices ([firmware.toml](firmware.toml)), 1 with console checks, 4 with a golden recorded from the emulator; they reached 6 of 7 modelled parts, not bmm150 ([coverage](../../../../docs/coverage.json)).
- E3: 3 unit tests.
