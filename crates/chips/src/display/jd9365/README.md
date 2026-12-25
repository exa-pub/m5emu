# JD9365

Jadard display controller, MIPI-DSI.

## For the model

- Paged vendor registers (E0h selects the page); the driver reads RDDID (04h) and fails its init
  without an answer ([waveshare esp_lcd_jd9365](https://github.com/waveshareteam/waveshare-ESP32-components/tree/master/display/lcd/esp_lcd_jd9365)).
- Waveshare ESP32-P4-WIFI6-Touch-LCD-8 and -10.1 (800x1280), -3.4C (800x800) and -4C (720x720),
  driven as DPI (video-mode) panels.
- m5emu: modelled in [mod.rs](mod.rs) as a DCS panel taking the video stream; the RDDID bytes are a
  guess.
- In video mode MADCTL (36h) still turns the picture: D1 the sources (left and right), D0 the gates
  (top and bottom) (datasheet p. 156).

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: 7 proofs reached it (7 with console checks, 7 with a golden picture) on 5 devices, of 7 on devices that carry it ([coverage](../../../../../docs/coverage.json)).
- E3: 1 unit test here; not reviewed whether their expected values come from the datasheet or from the model.
- E3 (robustness): `tests/fuzz.rs` sends it any command and data stream without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 1 guess marked in the code; none listed under Known discrepancies yet.

## Datasheets

- [JD9365DA-H3 datasheet V0.01 (Espressif copy)](https://dl.espressif.com/AE/esp-iot-solution/JD9365DA-H3_DS_V0.01_20200819.pdf)

## Reference drivers

- [espressif esp_lcd_jd9365](https://components.espressif.com/components/espressif/esp_lcd_jd9365)
- [waveshare esp_lcd_jd9365](https://github.com/waveshareteam/waveshare-ESP32-components/tree/master/display/lcd/esp_lcd_jd9365)
