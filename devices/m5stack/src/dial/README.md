# M5Stack Dial

`dial`, an M5StampS3 (ESP32-S3FN8) in a round case: a 1.28" 240 × 240 round GC9A01 with an
FT3267 touch panel, a rotary encoder in the ring round it, the glass pressed as a key, a BM8563,
a WS1850S RFID reader and a buzzer; 6-36 V DC in, a battery connector, Port A and B.

- Product page: <https://docs.m5stack.com/en/core/M5Dial>
- Description and looks: [device.toml](device.toml); official firmware: [firmware.toml](firmware.toml)
- Parts on pins and wiring: [mod.rs](mod.rs) (from the docs' pin map, the schematic and M5GFX)

Emulated: UIFlow2.0 v2.5.5 boots to its start-up screen, turns its pages with the encoder and
takes touches. Not modelled: the WS1850S (nothing answers at 0x28), powering down through HOLD.

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3 (M5StampS3)](../../../../crates/soc/esp32s3) | |
| display | [GC9A01](../../../../crates/chips/src/display/gc9a01) | SPI |
| touch | FT3267, as [FT5x06](../../../../crates/chips/src/touch/ft5x06) | I2C 0x38 |
| rtc | [BM8563](../../../../crates/chips/src/rtc/bm8563) | I2C 0x51 |
| rfid | WS1850S (no model) | I2C 0x28 |

Other parts: the encoder (A G41, B G40; 16 detents, 64 pulses a turn), the key under the glass
(G42), a buzzer (G3).

## Links

- schematic: <https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/499/Sch_M5Dial.pdf>
- [M5Dial library](https://github.com/m5stack/M5Dial), [M5Unified](https://github.com/m5stack/M5Unified),
  [M5GFX](https://github.com/m5stack/M5GFX)
- [UIFlow2](https://github.com/m5stack/uiflow-micropython), [M5Burner](https://docs.m5stack.com/en/download)

## Looks

51.0 × 51.0 × 32.3 mm, 46.3 g (docs); a white round body, a light grey knurled ring that turns,
the round glass in its middle.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 0 with console checks, 1 with a golden recorded from the emulator; they reached 3 of 3 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 2 guesses marked in the code.
