# GC9503

GalaxyCore display controller, RGB (a MIPI-DSI variant also exists).

Modelled in m5emu: [mod.rs](mod.rs) (3-wire commands, the RGB stream; the vendor tables are accepted and ignored).

## For the model

- 3-wire SPI for commands plus parallel RGB for pixels ([esp-bsp README](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/lcd/esp_lcd_gc9503/README.md#L24)).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 5 firmware proofs reached it (2 with console checks, 5 with a golden picture) on 3 devices, of 5 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 1 unit test in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any command and data stream without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.

## Datasheets

- [GC9503CV DataSheet V1.2.pdf](https://dl.espressif.com/AE/esp-dev-kits/GC9503CV%20DataSheet%20V1.2.pdf) (dl.espressif.com copy, from the research)
- [GC9503NP datasheet V1.7 (esp-dev-kits copy)](https://github.com/espressif/esp-dev-kits/blob/master/docs/_static/esp32-s3-lcd-ev-board/datasheets/3.95_480x480_SmartDisplay/GC9503NP_DataSheet_V1.7.pdf)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [esp-bsp: esp_lcd_gc9503](https://github.com/espressif/esp-bsp/tree/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/lcd/esp_lcd_gc9503)
- [esp-iot-solution: esp_lcd_gc9503_mipi](https://github.com/espressif/esp-iot-solution/tree/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd/esp_lcd_gc9503_mipi)

## Devices using it (2 families, 2 variants)

[espressif/esp32_s3_lcd_ev_board](../../../../../devices/espressif/src/esp32_s3_lcd_ev_board), [kevin/yuying_313lcd](../../../../../devices/kevin/src/yuying_313lcd)
