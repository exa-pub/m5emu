# HX6538

Himax AI vision processor / co-processor, SPI.

## For the model

- Himax WiseEye2 (WE2) AI vision processor (SenseCAP Watcher; firmware flashed by [sscma_client_flasher_we2_spi.c](https://github.com/Seeed-Studio/SenseCAP-Watcher-Firmware/blob/8e37f7ccd3d836bb99f483e0f6e74e8252406644/components/sscma_client/src/sscma_client_flasher_we2_spi.c)) running Seeed's SSCMA firmware, linked to the ESP32-S3 over SPI. m5emu: [mod.rs](mod.rs) models the firmware's protocol (the SPI transport and the AT commands the client uses), not the chip; its camera and networks are not modelled.
- SPI transport: 4-byte header with feature 0x10 and commands read 0x01, write 0x02, available 0x03, start 0x04, stop 0x05, reset 0x06; payload up to 250 bytes plus a 2-byte checksum ([sscma_client_io_spi.c](https://github.com/Seeed-Studio/SenseCAP-Watcher-Firmware/blob/8e37f7ccd3d836bb99f483e0f6e74e8252406644/components/sscma_client/src/sscma_client_io_spi.c#L22-L36)).
- On top: text commands "AT+ID?", "AT+VER?" ... ending in CR LF; replies and events are JSON lines framed as "\r{" ... "}\n" ([sscma_client_commands.h](https://github.com/Seeed-Studio/SenseCAP-Watcher-Firmware/blob/8e37f7ccd3d836bb99f483e0f6e74e8252406644/components/sscma_client/include/sscma_client_commands.h#L3-L28)).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 2 firmware proofs reached it (2 with console checks, 2 with a golden picture) on 1 device, of 3 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 3 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any SPI transfer without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 1 guess marked in the code; none listed under Known discrepancies yet.

## Datasheets

- [HX6538_datasheet.pdf](https://github.com/Seeed-Studio/OSHW-SenseCAP-Watcher/blob/main/Hardware/HX6538_datasheet.pdf) (github.com copy, from the research)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [SenseCAP-Watcher-Firmware: components/sscma_client](https://github.com/Seeed-Studio/SenseCAP-Watcher-Firmware/blob/8e37f7ccd3d836bb99f483e0f6e74e8252406644/components/sscma_client/src/sscma_client_ops.c)

## Devices using it (1 families, 1 variants)

[seeed/sensecap_watcher](../../../../../devices/seeed/src/sensecap_watcher)
