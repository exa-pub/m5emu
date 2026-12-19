# STM8 (co-processor)

STMicroelectronics IO expander, I2C, I2C address 0x11.

## For the model

- STM8 MCU with board-specific firmware: model the firmware's protocol, not the MCU. m5emu: a stub (`mod.rs`) that acknowledges every byte and counts the LCD-reset command.
- The only use found: xiaozhi writes the single byte 0x04 to address 17 (0x11) at 400 kHz to reset the LCD before panel init ([labplus_ledong_v2.cc](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/labplus/ledong-v2/labplus_ledong_v2.cc#L17-L18), [L95-L109](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/labplus/ledong-v2/labplus_ledong_v2.cc#L95-L109)). Other commands are (unverified).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 1 firmware proof reached it (1 with console checks, 1 with a golden picture) on 1 device, of 1 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 1 unit test in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 1 guess marked in the code; none listed under Known discrepancies yet.
- The model is a stub: it answers enough for firmware to go on, nothing more.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [xiaozhi: labplus/ledong-v2](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/labplus/ledong-v2/labplus_ledong_v2.cc)

## Devices using it (1 families, 1 variants)

[labplus/ledong_v2](../../../../../devices/labplus/src/ledong_v2)
