# M5Stack Basic, Gray, M5GO, Fire

The first-generation Core (`core-basic`, `core-gray`, `m5go`, `fire`).

- Product pages: <https://docs.m5stack.com/en/core/basic>, <https://docs.m5stack.com/en/core/gray>,
  <https://docs.m5stack.com/en/core/m5go>, <https://docs.m5stack.com/en/core/fire>
- Description and looks: [device.toml](device.toml); official firmware: [firmware.toml](firmware.toml)
- Parts on pins and wiring: [mod.rs](mod.rs)
- Chips: [IP5306](../../../../crates/chips/src/power/ip5306), [MPU6886](../../../../crates/chips/src/motion/mpu6886),
  [ILI9342C](../../../../crates/chips/src/display/ili9342c), [SD card](../../../../crates/chips/src/storage/sdcard),
  [SK6812](../../../../crates/chips/src/led/sk6812)
