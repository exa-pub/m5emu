# HX8394

Himax display controller, MIPI-DSI.

## For the model

- Waveshare ESP32-P4-WIFI6-Touch-LCD-5 (720x1280), driven as a DPI (video-mode) panel; the driver reads nothing back ([waveshare esp_lcd_hx8394](https://github.com/waveshareteam/waveshare-ESP32-components/tree/master/display/lcd/esp_lcd_hx8394)).
- m5emu: modelled in [mod.rs](mod.rs) as a DCS panel taking the video stream.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 1 firmware proof reached it (1 with console checks, 1 with a golden picture) on 1 device, of 1 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: no unit tests.
- E3 (robustness): `tests/fuzz.rs` sends it any command and data stream without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [waveshare esp_lcd_hx8394](https://github.com/waveshareteam/waveshare-ESP32-components/tree/master/display/lcd/esp_lcd_hx8394)
