# ST77922

Sitronix display controller, SPI, QSPI, RGB or MIPI-DSI.

## For the model

- Vendor pages via 0xF0/0xF1/0xF2 ([driver](https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd/esp_lcd_st77922/priv_include/st77922_interface.h#L21)); QSPI framing as for the ST77916.
- Integrated touch: not seen in esp-iot-solution (unverified).
- m5emu: modelled in [mod.rs](mod.rs) (the QSPI DCS side) and [touch.rs](touch.rs) (the touch side at I2C 0x55, from xiaozhi's LCDWIKI board code).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 2 firmware proofs reached it (2 with console checks, 2 with a golden picture) on 1 device, of 2 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 2 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 3 guesses marked in the code; none listed under Known discrepancies yet.

## Datasheets

- [ST77922_SPEC_V1.2.pdf](https://github.com/Freenove/Freenove_ESP32_S3_Display/blob/main/Datasheet/ST77922_SPEC_V1.2.pdf) (github.com copy, from the research)
- [ST77922 spec V0.1 (Espressif copy)](https://dl.espressif.com/AE/esp-iot-solution/ST77922_SPEC_V0.1.pdf)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [esp-iot-solution: esp_lcd_st77922](https://github.com/espressif/esp-iot-solution/tree/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd/esp_lcd_st77922)

## Devices using it (1 families, 1 variants)

[lcdwiki/es3c35p](../../../../../devices/lcdwiki/src/es3c35p)
