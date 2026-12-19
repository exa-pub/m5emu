# Kevin C3

ESP32-C3 board without a display; audio: ES8311.

Research records: `kevin-c3` (fit poor). Emulated as `--device kevin-c3` ([mod.rs](mod.rs), [device.toml](device.toml)) on the ESP32-C3:
the ES8311 with its amplifier enable, the ring of eight WS2812, BOOT. Proven with xiaozhi v2.6.0
(`kevin-c3`): it burns the VDD_SPI_AS_GPIO eFuse, enters Wi-Fi configuration and plays its
prompt; holding BOOT runs the audio test (it needed the C3's I2S, its SPI2 DMA and eFuse
programming, added for it).

Known discrepancies: the amplifier is not named; flash size is xiaozhi's default; the enclosure
is a guess.

## Summary

- SoC: ESP32-C3, 1 cores at 160 MHz; flash size unknown, no PSRAM
- Display: none
- Audio: ES8311; mics: 1 x analog MEMS; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-C3](../../../../crates/soc/esp32c3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |

Other parts: 8x addressable RGB LED ring (data GPIO5, controllable over MCP tools)

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- firmware: [xiaozhi board kevin/c3](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/kevin/c3)
- sources: [xiaozhi-esp32: c3/kevin_c3_board.cc](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/kevin/c3/kevin_c3_board.cc), [xiaozhi-esp32: c3/config.json](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/kevin/c3/config.json)

## Looks

- inputs: BOOT button GPIO6

## Confidence

low - Board code only; no vendor page found. Flash only implied (>=16 MB) by the xiaozhi C3 default partition table; mic, amp, power unknown.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 2 with console checks, 0 with a golden recorded from the emulator; they reached 1 of 1 modelled part ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
