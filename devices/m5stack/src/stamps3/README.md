# M5Stack StampS3

`stamps3`, the ESP32-S3FN8 stamp module on its own: a key on G0, a WS2812B-2020 RGB LED on G21,
USB-C to the S3's own USB, its pins on 2.54 mm and 1.27 mm pads. The Dial
([dial](../dial)) and the Cardputer ([cardputer](../cardputer)) are built around it.

- Product page: <https://docs.m5stack.com/en/core/StampS3>
- Description and looks: [device.toml](device.toml); official firmware: [firmware.toml](firmware.toml)
- Parts on pins: [mod.rs](mod.rs) (from the schematic and M5Unified's pin table)

Emulated: UIFlow2.0 v2.5.5 boots to the MicroPython REPL on its USB CDC port, lights the LED
and reads the key.

## Links

- schematic: <https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/522/Sch_M5StampS3_v0.2.pdf>
- [M5Unified](https://github.com/m5stack/M5Unified), [UIFlow2](https://github.com/m5stack/uiflow-micropython),
  [M5Burner](https://docs.m5stack.com/en/download)

## Looks

24.0 × 18.0 × 4.7 mm, 3.0 g (docs); an orange cover with the key and the LED, the pads round
the edges, USB-C at one end.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 0 with a golden recorded from the emulator; they reached 1 of 1 modelled part ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
