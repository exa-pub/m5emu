# M5StickC, M5StickC Plus

ESP32-PICO-D4 (4 MB flash in the package, no PSRAM) with a small IPS display on its own SPI pins, an AXP192, an MPU6886,
a BM8563, an SPM1423 PDM microphone, two keys, a red LED and an infrared LED. The Plus has the larger display
(ST7789V2, 135x240, against the ST7735S, 80x160) and a buzzer.

Not in the device research (which covers voice-capable boards). In m5emu as: stickc, stickc-plus.

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32](../../../../crates/chips/src/soc/esp32/README.md) (PICO-D4) | |
| display | [ST7735](../../../../crates/chips/src/display/st7735/README.md) (StickC) / [ST7789](../../../../crates/chips/src/display/st7789/README.md) (Plus) | SPI, 3-wire |
| power | [AXP192](../../../../crates/chips/src/power/axp192/README.md) | I2C 0x34 |
| imu | [MPU6886](../../../../crates/chips/src/motion/mpu6886/README.md) | I2C 0x68 |
| rtc | [BM8563](../../../../crates/chips/src/rtc/bm8563/README.md) | I2C 0x51 |
| mic | [SPM1423HM4H-B](../../../../crates/chips/src/audio/spm1423hm4h_b/README.md) | PDM, CLK G0, DATA G34 |

## Links

- product: [M5StickC](https://docs.m5stack.com/en/core/m5stickc), [M5StickC Plus](https://docs.m5stack.com/en/core/m5stickc_plus)
- firmware: [M5Unified](https://github.com/m5stack/M5Unified), [M5StickC (legacy)](https://github.com/m5stack/M5StickC), [M5StickCPlus (legacy)](https://github.com/m5stack/M5StickC-Plus)
- pin table: the doc comment at the top of this crate's `lib.rs`
- runnable images: [firmware.toml](firmware.toml)

## Looks

- StickC 48.2 x 25.5 x 13.7 mm, 15.1 g; Plus 48.0 x 24.0 x 13.5 mm, 16.9 g; PC plastic shell ([StickC](https://docs.m5stack.com/en/core/m5stickc), [Plus](https://docs.m5stack.com/en/core/m5stickc_plus))
- ports: USB-C, Grove (HY2.0-4P), G0/G26/G36 header; 3D models: [StickC STL](https://github.com/m5stack/M5_Hardware/tree/master/Products/K016-C_StickC/Structures), [Plus STL](https://github.com/m5stack/M5_Hardware/tree/master/Products/K016-P_StickC-Plus/Structures)

Key A is the large M5 key on the front (G37); key B on the side (G39); power key on the other side (AXP192 PEK).
AXP192: LDO2 = backlight, LDO3 = display supply, GPIO0 = microphone supply, EXTEN = 5 V out.
