# M5StickC Plus2

`stickc-plus2`, the StickC Plus without its AXP192: an ESP32-PICO-V3-02 (8 MB flash, 2 MB
PSRAM), a 1.14" 135 × 240 ST7789V2, an MPU6886, a BM8563, an SPM1423 PDM microphone, a buzzer,
three keys and a 200 mAh battery held on by GPIO4.

- Product page: <https://docs.m5stack.com/en/core/M5StickC%20PLUS2>
- Description and looks: [device.toml](device.toml); official firmware: [firmware.toml](firmware.toml)
- Parts on pins and wiring: [mod.rs](mod.rs) (from the docs' pin table, the schematic, M5GFX and
  M5Unified)

Emulated: the M5StickCPlus2 UserDemo V0.1 starts its microphone, runs its IMU test, moves on to
the BM8563 clock on key A and beeps the buzzer; UIFlow2.0 v2.5.5 boots to its home screen.
Not modelled: powering down from the battery (the board runs as with USB connected, which keeps
it on whatever HOLD says).

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32 (PICO-V3-02)](../../../../crates/soc/esp32) | |
| display | [ST7789V2](../../../../crates/chips/src/display/st7789) | SPI |
| imu | [MPU6886](../../../../crates/chips/src/motion/mpu6886) | I2C 0x68 |
| rtc | [BM8563](../../../../crates/chips/src/rtc/bm8563) | I2C 0x51 |
| mic | [SPM1423](../../../../crates/chips/src/audio/spm1423) | PDM |

Other parts: a passive buzzer on G2, the red LED and IR emitter on G19.

## Links

- schematic: <https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/512/Sch_M5StickC_Plus2_v0.5.pdf>
- [M5StickCPlus2 Arduino library](https://github.com/m5stack/M5StickCPlus2),
  [M5Unified](https://github.com/m5stack/M5Unified), [M5GFX](https://github.com/m5stack/M5GFX)
- [UIFlow2](https://github.com/m5stack/uiflow-micropython), [M5Burner](https://docs.m5stack.com/en/download)

## Looks

48.0 × 24.0 × 13.5 mm, 16.7 g (docs); the orange body of the StickC Plus, the glass above the
large M5 key, B on the right side, C (power) on the left side, the HAT header on the top edge,
the Grove port on the bottom.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 3 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 0 with console checks, 3 with a golden recorded from the emulator; they reached 3 of 4 modelled parts, not spm1423 ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 1 guess marked in the code.
