# SH8601

Sino Wealth AMOLED display controller, QSPI. Modelled in [mod.rs](mod.rs) with the shared DCS model ([dcs.rs](../dcs.rs)) on QSPI: 480x480 RAM, WRDISBV brightness (FFh after reset), the 368x448 glass.

## For the model

- QSPI framing: each transfer starts with a 32-bit word `opcode<<24 | cmd<<8`; opcode 0x02 writes a command, 0x32 writes pixels on four lines, 0x03 reads ([driver](https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd/esp_lcd_sh8601/esp_lcd_sh8601.c#L23)).
- Frame memory inside, up to 480x480 per Arduino_GFX ([Arduino_GFX](https://github.com/moononournation/Arduino_GFX/blob/e787ef37cb1549b22b0c96a89e13be27f2fab4ec/src/display/Arduino_SH8601.h#L7)).
- m5emu: modelled.

## Known discrepancies

Guesses of the model:

- WRDISBV is 10-bit in the datasheet; the model reads the first parameter as an 8-bit level.
- The 368x448 glass's offset in the RAM is a guess (0).
- RDDID reads 00h.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 3 firmware proofs reached it (2 with console checks, 3 with a golden picture) on 2 devices, of 3 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 1 unit test in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any command and data stream without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 3 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- [SH8601A0_DataSheet_Preliminary_V0.0_UCS_191107_1_.pdf](https://files.waveshare.com/wiki/common/SH8601A0_DataSheet_Preliminary_V0.0_UCS_191107_1_.pdf) (files.waveshare.com copy, from the research)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [esp-iot-solution: esp_lcd_sh8601](https://github.com/espressif/esp-iot-solution/tree/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd/esp_lcd_sh8601)
- [LovyanGFX: Panel_SH8601Z.inl](https://github.com/lovyan03/LovyanGFX/blob/6b09d5c3bec906ad1b4b736ef5bb0060f097cdf9/src/lgfx/v1/panel/Panel_SH8601Z.inl)
- [Arduino_GFX: Arduino_SH8601.cpp](https://github.com/moononournation/Arduino_GFX/blob/e787ef37cb1549b22b0c96a89e13be27f2fab4ec/src/display/Arduino_SH8601.cpp)

## Devices using it (2 families, 2 variants)

[waveshare/esp32_s3_touch_amoled_1_8](../../../../../devices/waveshare/src/esp32_s3_touch_amoled_1_8), [waveshare/esp32_c6_touch_amoled_1_8](../../../../../devices/waveshare/src/esp32_c6_touch_amoled_1_8)
