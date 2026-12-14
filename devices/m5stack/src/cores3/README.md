# M5Stack CoreS3

`cores3`, an ESP32-S3 device.

- Product page: <https://docs.m5stack.com/en/core/CoreS3>
- Description and looks: [device.toml](device.toml); official firmware: [firmware.toml](firmware.toml)
- Parts on pins and wiring: [mod.rs](mod.rs) (pin table at its top; taken from M5GFX's CoreS3 support)
- Chips: [AXP2101](../../../../crates/chips/src/power/axp2101), [AW9523B](../../../../crates/chips/src/io_expander/aw9523b),
  [BMI270](../../../../crates/chips/src/motion/bmi270), [FT6336U](../../../../crates/chips/src/touch/ft6336u),
  [BM8563](../../../../crates/chips/src/rtc/bm8563), [ILI9342C](../../../../crates/chips/src/display/ili9342c),
  [SD card](../../../../crates/chips/src/storage/sdcard), [ES7210](../../../../crates/chips/src/audio/es7210),
  [AW88298](../../../../crates/chips/src/audio/aw88298)
- Not modelled yet: BMM150, LTR-553ALS, GC0308 (see [the catalog](../../../../docs/catalog.md))
