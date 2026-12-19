# EK79007

Fitipower display controller, MIPI-DSI.

## For the model

- 1024x600 panel timing in esp-iot-solution ([header](https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd/esp_lcd_ek79007/include/esp_lcd_ek79007.h#L98)); lane count is set by register 0xB2 (0x10 two lanes, 0x00 four) ([driver](https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd/esp_lcd_ek79007/esp_lcd_ek79007.c#L22)). esp-iot-solution drives it as a DPI (video-mode) panel.
- m5emu: `dcs::Panel` with `Interface::Dsi` (mod.rs): DCS packets from the SoC's DSI host, the picture from its video stream; the vendor registers are kept without effect. The display is on from reset: its driver ends the init with sleep-out (11h) and never sends DISPON, reporting `disp_on_off` as unsupported ([driver](https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd/esp_lcd_ek79007/esp_lcd_ek79007.c#L115-L124)).

## Known discrepancies

- The EK79007 shows the picture once out of sleep without DISPON, because its driver never sends
  one; whether the controller needs it is not documented.

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: 6 proofs reached it (6 with console checks, 4 with a golden picture) on 4 devices, of 6 on devices that carry it ([coverage](../../../../../docs/coverage.json)).
- E3: no unit tests.
- E3 (robustness): `tests/fuzz.rs` sends it any command and data stream without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 1 entry under [Known discrepancies](#known-discrepancies).

## Datasheets

- [display_driver_chip_EK79007AD_datasheet.pdf](https://dl.espressif.com/dl/schematics/display_driver_chip_EK79007AD_datasheet.pdf) (dl.espressif.com copy, from the research)
- [EK79007 datasheet (Espressif copy)](https://dl.espressif.com/AE/esp-iot-solution/EK79007.pdf)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [esp-iot-solution: esp_lcd_ek79007](https://github.com/espressif/esp-iot-solution/tree/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd/esp_lcd_ek79007)

## Devices using it (3 families, 3 variants)

[espressif/esp32_p4_function_ev_board](../../../../../devices/espressif/src/esp32_p4_function_ev_board), [wireless_tag/wtp4c5mp07s](../../../../../devices/wireless_tag/src/wtp4c5mp07s), [waveshare/esp32_p4_wifi6_touch_lcd](../../../../../devices/waveshare/src/esp32_p4_wifi6_touch_lcd) (option)
