# ST77916

Sitronix display controller, QSPI (also SPI, MIPI-DSI per esp-iot-solution). Modelled in [mod.rs](mod.rs) with the shared DCS model ([dcs.rs](../dcs.rs)) on QSPI: 360x360, IPS; the round mask is drawn by the page.

## For the model

- QSPI framing: each transfer starts with a 32-bit word `opcode<<24 | cmd<<8`; opcode 0x02 writes a command, 0x32 writes pixels on four lines, 0x0B reads ([driver](https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd/esp_lcd_st77916/esp_lcd_st77916_spi.c#L24)).
- 360x360 round panels ([LovyanGFX](https://github.com/lovyan03/LovyanGFX/blob/6b09d5c3bec906ad1b4b736ef5bb0060f097cdf9/src/lgfx/v1/panel/Panel_ST77916.hpp#L13)); frame memory inside; vendor pages via 0xF0.
- m5emu: modelled.

## Known discrepancies

Guesses of the model:

- The vendor pages (F0h..F3h) are kept as extension registers, not as banks that shadow DCS commands; the vendor init writes nothing that would tell.
- RDDID reads 00h.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 19 firmware proofs reached it (15 with console checks, 19 with a golden picture) on 11 devices, of 19 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 1 unit test in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any command and data stream without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 2 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- [ST77916 spec V1.0 (Espressif copy)](https://dl.espressif.com/AE/esp-iot-solution/ST77916_SPEC_V1.0.pdf)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [esp-iot-solution: esp_lcd_st77916](https://github.com/espressif/esp-iot-solution/tree/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd/esp_lcd_st77916)
- [LovyanGFX: Panel_ST77916.inl](https://github.com/lovyan03/LovyanGFX/blob/6b09d5c3bec906ad1b4b736ef5bb0060f097cdf9/src/lgfx/v1/panel/Panel_ST77916.inl)
- [Arduino_GFX: Arduino_ST77916.cpp](https://github.com/moononournation/Arduino_GFX/blob/e787ef37cb1549b22b0c96a89e13be27f2fab4ec/src/display/Arduino_ST77916.cpp)

## Devices using it (6 families, 9 variants)

[espressif/esp_vocat](../../../../../devices/espressif/src/esp_vocat), [cyberai/vocat](../../../../../devices/cyberai/src/vocat), [guition/taiji_pi_s3](../../../../../devices/guition/src/taiji_pi_s3), [waveshare/esp32_s3_touch_lcd_1_85](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_1_85), [guition/jc3636k718c](../../../../../devices/guition/src/jc3636k718c), [movecall/moji2](../../../../../devices/movecall/src/moji2)
