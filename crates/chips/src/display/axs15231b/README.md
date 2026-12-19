# AXS15231B

AXS display controller with integrated touch, QSPI (also SPI, I80, MIPI-DSI per esp-iot-solution). The display side is modelled in [mod.rs](mod.rs) with the shared DCS model ([dcs.rs](../dcs.rs)) on QSPI: RAMWR / RAMWRC bands without RASET, the 320x480 glass. The touch part (I2C 0x3B) is modelled in [touch.rs](touch.rs), compiled as `chips::touch::axs15231b`.

## For the model

- QSPI framing: each transfer starts with a 32-bit word `opcode<<24 | cmd<<8`; opcode 0x02 writes a command, 0x32 writes pixels on four lines, 0x0B reads ([driver](https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd/esp_lcd_axs15231b/esp_lcd_axs15231b.c#L28)).
- Touch on I2C 0x3B ([esp-iot-solution](https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd/esp_lcd_axs15231b/include/esp_lcd_axs15231b.h#L282)); read by writing an 11-byte command starting `B5 AB A5 5A` and then reading the points ([driver](https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd/esp_lcd_axs15231b/esp_lcd_axs15231b.c#L493)).
- Panel size varies: Arduino_GFX defaults to 360x640 ([Arduino_GFX](https://github.com/moononournation/Arduino_GFX/blob/e787ef37cb1549b22b0c96a89e13be27f2fab4ec/src/display/Arduino_AXS15231B.h#L10)), esp-iot-solution ships a 240x960 DSI timing.
- m5emu: display and touch (read command, one-point report) modelled.

## Known discrepancies

Guesses of the model:

- The RAM is taken as 360 x 640 (Arduino_GFX's default panel size).
- RDDID reads 00h.
- 0x22 at the end of the vendor init (DCS: all pixels off) is not modelled.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 6 firmware proofs reached it (2 with console checks, 6 with a golden picture) on 3 devices, of 6 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 2 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 3 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- [AXS15231B datasheet V0.5 (Espressif copy)](https://dl.espressif.com/AE/esp_iot_solution/AXS15231B_Datasheet_V0.5_20230306.pdf)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Known discrepancies

Guesses of the touch model:

- One point. The event bits read 0 at the first report of a press and 2 while it is held;
  the gesture byte reads 0; a lift reads a count of 0 and zeros.
- The report is the same whether or not the read command came first; bytes after the point
  read 0.
- INT is held low while a finger is down.

## Reference drivers

- [esp-iot-solution: esp_lcd_axs15231b.c (touch read)](https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd/esp_lcd_axs15231b/esp_lcd_axs15231b.c#L476)
- [xiaozhi: waveshare-s3-touch-lcd-3.49.cc (touch read)](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/waveshare/esp32-s3-touch-lcd-3.49/waveshare-s3-touch-lcd-3.49.cc#L189)
- [esp-iot-solution: esp_lcd_axs15231b](https://github.com/espressif/esp-iot-solution/tree/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd/esp_lcd_axs15231b)
- [Arduino_GFX: Arduino_AXS15231B.cpp](https://github.com/moononournation/Arduino_GFX/blob/e787ef37cb1549b22b0c96a89e13be27f2fab4ec/src/display/Arduino_AXS15231B.cpp)

## Devices using it (2 families, 3 variants)

[waveshare/esp32_s3_touch_lcd_3_49](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_3_49), [waveshare/esp32_s3_touch_lcd_3_5](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_3_5)
