# HX8394

Himax display controller, MIPI-DSI.

## For the model

- Waveshare ESP32-P4-WIFI6-Touch-LCD-5 (720x1280), driven as a DPI (video-mode) panel; the driver reads nothing back ([waveshare esp_lcd_hx8394](https://github.com/waveshareteam/waveshare-ESP32-components/tree/master/display/lcd/esp_lcd_hx8394)).
- m5emu: modelled in [mod.rs](mod.rs) as a DCS panel taking the video stream.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), baseline of the phase-1 audit (2026-12-19):

- E4: 2 firmware proofs (2 with console checks, 2 with a golden picture) on 1 device that carry it ([catalog](../../../../../docs/catalog.md#chips)). Not instrumented: a proof may never address the chip, and goldens were recorded from the emulator.
- E3: no unit tests.
- E2: the facts under *For the model* cite pinned drivers or datasheets.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [waveshare esp_lcd_hx8394](https://github.com/waveshareteam/waveshare-ESP32-components/tree/master/display/lcd/esp_lcd_hx8394)
