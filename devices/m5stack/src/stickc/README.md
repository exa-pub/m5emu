# M5StickC, M5StickC Plus

`stickc`, `stickc-plus`: an ESP32-PICO-D4 (4 MB flash in the package, no PSRAM) with a small IPS
display on its own SPI pins, an AXP192, an MPU6886, a BM8563, an SPM1423 PDM microphone, two keys,
a red LED and an infrared LED. The Plus has the larger display (ST7789V2, 135x240, against the
ST7735S, 80x160) and a buzzer.

- Product pages: <https://docs.m5stack.com/en/core/m5stickc>, <https://docs.m5stack.com/en/core/m5stickc_plus>
- Description and looks: [device.toml](device.toml); official firmware: [firmware.toml](firmware.toml)
- Parts on pins and wiring: [mod.rs](mod.rs) (pin table at its top)

Not in the device research (which covers voice-capable boards).

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32](../../../../crates/soc/esp32/README.md) (PICO-D4) | |
| display | [ST7735S](../../../../crates/chips/src/display/st7735s/README.md) (StickC) / [ST7789](../../../../crates/chips/src/display/st7789/README.md) (Plus) | SPI, 3-wire |
| power | [AXP192](../../../../crates/chips/src/power/axp192/README.md) | I2C 0x34 |
| imu | [MPU6886](../../../../crates/chips/src/motion/mpu6886/README.md) | I2C 0x68 |
| rtc | [BM8563](../../../../crates/chips/src/rtc/bm8563/README.md) | I2C 0x51 |
| mic | [SPM1423HM4H-B](../../../../crates/chips/src/audio/spm1423/README.md) | PDM, CLK G0, DATA G34 |

## Links

- firmware: [M5Unified](https://github.com/m5stack/M5Unified), [M5StickC (legacy)](https://github.com/m5stack/M5StickC), [M5StickCPlus (legacy)](https://github.com/m5stack/M5StickC-Plus)
- firmware: [M5StickCPlus2 UserDemo v0.1](https://m5burner-cdn.m5stack.com/firmware/bdbc284c5b9215cc46494bef25be969f.bin) (factory; for the StickC Plus2, an ESP32-PICO-V3-02 without the AXP192, which m5emu has no device for)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- StickC 48.2 x 25.5 x 13.7 mm, 15.1 g; Plus 48.0 x 24.0 x 13.5 mm, 16.9 g; PC plastic shell ([StickC](https://docs.m5stack.com/en/core/m5stickc), [Plus](https://docs.m5stack.com/en/core/m5stickc_plus))
- ports: USB-C, Grove (HY2.0-4P), G0/G26/G36 header; 3D models: [StickC STL](https://github.com/m5stack/M5_Hardware/tree/master/Products/K016-C_StickC/Structures), [Plus STL](https://github.com/m5stack/M5_Hardware/tree/master/Products/K016-P_StickC-Plus/Structures)

Key A is the large M5 key on the front (G37); key B on the side (G39); power key on the other side (AXP192 PEK).
AXP192: LDO2 = backlight, LDO3 = display supply, GPIO0 = microphone supply, EXTEN = 5 V out.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 7 proofs on 2 of 2 devices ([firmware.toml](firmware.toml)), 3 with console checks, 7 with a golden recorded from the emulator; they reached 5 of 6 modelled parts, not spm1423 ([coverage](../../../../docs/coverage.json)).
- E3: 3 unit tests.
