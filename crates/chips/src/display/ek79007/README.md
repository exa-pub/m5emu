# EK79007

Fitipower display controller, MIPI-DSI.

## For the model

- 1024x600 panel timing in esp-iot-solution ([header](https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd/esp_lcd_ek79007/include/esp_lcd_ek79007.h#L98)); lane count is set by register 0xB2 (0x10
  two lanes, 0x00 four) ([driver](https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd/esp_lcd_ek79007/esp_lcd_ek79007.c#L22)). esp-iot-solution drives it as a DPI (video-mode) panel.
- 36h holds the scan directions UPDN and SHLR only, and they rule only with the PINCTL pin low:
  high, its default, hands them to the UPDN and SHLR pins (datasheet rev 1.0, p. 12, p. 26). The
  boards strap those pins of the glass ([ESP32-P4-HMI-SubBoard](https://dl.espressif.com/dl/schematics/esp32-p4-function-ev-board-lcd-subboard-schematics.pdf):
  UPDN high, SHLR low), so the model turns nothing by 36h and a device's glass is as its straps
  leave it.
- m5emu: `dcs::Panel` with `Interface::Dsi` (mod.rs): DCS packets from the SoC's DSI host, the
  picture from its video stream; the vendor registers are kept without effect. Its driver ends the
  init with sleep-out (11h) and never sends DISPON, reporting `disp_on_off` as unsupported
  ([driver](https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd/esp_lcd_ek79007/esp_lcd_ek79007.c#L115-L124)).

## Known discrepancies

- The display shows the picture once out of sleep, without DISPON, because its driver never sends
  one; whether the controller needs it is not documented.
- PINCTL is taken as high on every glass (**guess**: the 7" modules do not bring the pin out). It
  fits Espressif's BSP, which writes 36h = 03h or nothing, by its software rotation setting, on the
  same glass.

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: 8 proofs reached it (8 with console checks, 6 with a golden picture) on 4 devices, of 8 on devices that carry it ([coverage](../../../../../docs/coverage.json)).
- E3: no unit tests.
- E3 (robustness): `tests/fuzz.rs` sends it any command and data stream without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 2 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- [display_driver_chip_EK79007AD_datasheet.pdf](https://dl.espressif.com/dl/schematics/display_driver_chip_EK79007AD_datasheet.pdf) (dl.espressif.com copy)
- [EK79007 datasheet (Espressif copy)](https://dl.espressif.com/AE/esp-iot-solution/EK79007.pdf)

## Reference drivers

- [esp-iot-solution: esp_lcd_ek79007](https://github.com/espressif/esp-iot-solution/tree/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd/esp_lcd_ek79007)
