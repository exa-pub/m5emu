# MagiClick C3 (神奇按钮)

ESP32-C3 board with a 128x128 TFT LCD (NV3023, SPI) display; audio: ES8311. 2 variants below.

Research records: `magiclick-c3--c3-nv3023`, `magiclick-c3--c3-v2-gc9a01` (fit poor). Emulated as `--device magiclick-c3` (NV3023) and `--device magiclick-c3-v2` (GC9107)
([mod.rs](mod.rs), [device.toml](device.toml)): the panel, the ES8311, the WS2812 and the key.
Proven with xiaozhi v1.9.4 (Wi-Fi setup screen; the key starts the audio test). xiaozhi v2.6.0
panics at start on both, in the boards' own `SetupUI`, which styles `content_`, an object only
the WeChat layout creates (the MagiClick 2.4's bug): a firmware bug, not run as a proof.

Known discrepancies: no schematic or vendor page of a C3 MagiClick exists — the amplifier is
taken as switched by the PA line, the battery's divider is not modelled, the flash size is
xiaozhi's 16 MB partition table's, and the looks are the S3 MagiClick's keycap shell.

## Common to all variants

- SoC: ESP32-C3, 1 cores at 160 MHz; flash size unknown, no PSRAM
- Audio: ES8311; mics: 1 x analog MEMS; duplex full, echo reference codec-internal

## Variants

### C3 (NV3023)

- Display: 128x128 TFT LCD (NV3023, SPI)

### C3 V2 (GC9A01)

- Display: 128x128 TFT LCD (GC9107 (driven by esp_lcd_gc9a01 with GC9107 init table), SPI)

## Parts

| Function | Part | Bus | Only on |
| --- | --- | --- | --- |
| soc | [ESP32-C3](../../../../crates/soc/esp32c3) |  |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |  |
| display | [NV3023](../../../../crates/chips/src/display/nv3023) | SPI | C3 |
| display | [GC9107](../../../../crates/chips/src/display/gc9107) | SPI | C3 V2 |
| display (alt) | [GC9A01](../../../../crates/chips/src/display/gc9a01) | SPI | C3 V2 |

Other parts: 1x addressable LED (status LED GPIO0)

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- firmware: xiaozhi boards [c3](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/magiclick/c3), [c3-v2](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/magiclick/c3-v2)
- sources: [xiaozhi-esp32: c3/config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/magiclick/c3/config.h), [xiaozhi-esp32: c3/magiclick_c3_board.cc](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/magiclick/c3/magiclick_c3_board.cc), [xiaozhi-esp32: c3/config.json](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/magiclick/c3/config.json), [github.com](https://github.com/MakerM0), [xiaozhi-esp32: c3-v2/config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/magiclick/c3-v2/config.h) (+2 more in the research)

## Looks

- estimate: same keycap-style shell as the S3 MagiClick (central mechanical key over a small screen, side buttons, USB-C); no C3-specific listing or dimensions found ([repo](https://github.com/MakerM0/MagiClick-esp32s3))
- C3 (NV3023): inputs: one button GPIO2 (BOOT_BUTTON_GPIO)
- C3 V2 (GC9A01): inputs: one button GPIO2 (BOOT_BUTTON_GPIO)

## Confidence

C3 (NV3023): low - Board code only; no vendor page, BOM or schematic for a C3 MagiClick found (MakerM0's public repos cover S3 2.0-2.5 and the CH582F original). Flash size only implied (>=16 MB) by the xiaozhi C3 default partition table 16m_c3.csv; chip variant, mic, amp, battery unverified.; C3 V2 (GC9A01): low - Board code only; no vendor page, BOM or schematic for a C3 MagiClick found (MakerM0's public repos cover S3 2.0-2.5 and the CH582F original). Flash size only implied (>=16 MB) by the xiaozhi C3 default partition table 16m_c3.csv; chip variant, mic, amp, battery unverified. Census display hint GC9A01 is the driver name: the panel controller is GC9107.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 2 of 2 devices ([firmware.toml](firmware.toml)), 2 with console checks, 2 with a golden recorded from the emulator; they reached 3 of 3 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
