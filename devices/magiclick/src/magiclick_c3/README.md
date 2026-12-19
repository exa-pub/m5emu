# MagiClick C3 (神奇按钮)

ESP32-C3 keycap-style board with a 128x128 TFT LCD and an ES8311 codec, in two revisions that
differ in the panel. Known from xiaozhi's board code only: no vendor page, BOM or schematic of a
C3 MagiClick exists (MakerM0's public repositories cover the S3 2.0-2.5 and the CH582F original).

Emulated as `--device magiclick-c3` (NV3023) and `--device magiclick-c3-v2` (GC9107)
([mod.rs](mod.rs), [device.toml](device.toml)): the panel, the ES8311, the WS2812 and the key.
Firmware: [firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-C3, 1 core at 160 MHz; flash size unknown, no PSRAM
- Display: 128x128 TFT LCD, SPI: NV3023 (C3) or GC9107 (C3 V2, driven by esp_lcd_gc9a01 with a
  GC9107 init table)
- Audio: ES8311; mics: 1 x analog MEMS; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus | Only on |
| --- | --- | --- | --- |
| soc | [ESP32-C3](../../../../crates/soc/esp32c3) |  |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |  |
| display | [NV3023](../../../../crates/chips/src/display/nv3023) | SPI | C3 |
| display | [GC9107](../../../../crates/chips/src/display/gc9107) | SPI | C3 V2 |
| display (alt) | [GC9A01](../../../../crates/chips/src/display/gc9a01) | SPI | C3 V2 |

Other parts: 1x addressable LED (status, GPIO 0)

## Links

- xiaozhi boards: [c3](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/magiclick/c3) ([config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/magiclick/c3/config.h),
  [magiclick_c3_board.cc](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/magiclick/c3/magiclick_c3_board.cc), [config.json](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/magiclick/c3/config.json)),
  [c3-v2](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/magiclick/c3-v2) ([config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/magiclick/c3-v2/config.h))
- maker: [MakerM0](https://github.com/MakerM0)

## Looks

- an estimate: the same keycap-style shell as the S3 MagiClick (central mechanical key over a
  small screen, side buttons, USB-C); no C3 listing or dimensions found
  ([repo](https://github.com/MakerM0/MagiClick-esp32s3))
- inputs: one button (GPIO 2, BOOT_BUTTON_GPIO)

## Known discrepancies

- The amplifier is taken as switched by the PA line.
- The battery's divider is not modelled.
- The flash size is xiaozhi's C3 partition table's (16m_c3.csv, so at least 16 MB).
- Unverified: the chip variant, the microphone, the amplifier, the battery.
- The looks are the S3 MagiClick's keycap shell.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 2 of 2 devices ([firmware.toml](firmware.toml)), 2 with console checks, 2 with a golden (recorded here); they reached 3 of 3 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
