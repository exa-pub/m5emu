# CST9220

Hynitron touch controller, I2C. Modelled in [mod.rs](mod.rs): one model of the HYN series with
16-bit addresses, which serves the CST9220, CST9217, CST226SE and CST328 as a `Variant`.

## For the model

- I2C 0x5A ([esp-iot-solution](https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd_touch/esp_lcd_touch_cst9220/include/esp_lcd_touch_cst9220.h#L47)); 16-bit register addresses: report 0xD000, sleep 0xD105, normal mode 0xD109, resolution 0xD1F8, chip ID 0xD224 ([driver](https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd_touch/esp_lcd_touch_cst9220/esp_lcd_touch_cst9220.c#L22)).
- Chip ID 0x9220, shared driver with the CST9217 ([SensorLib](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvCST92xx.hpp#L114)).
- m5emu: modelled — the command page (D1xx, the 0x0002 mode echo), identity registers, report and acknowledge, sleep.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 5 firmware proofs reached it (3 with console checks, 5 with a golden picture) on 4 devices, of 6 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 4 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 5 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- No official datasheet from the maker linked yet.

## Known discrepancies

Guesses of the model:

- Identity values other than the chip type: check code 0xCACA0000, firmware version 0x00010000,
  checksums 0x00005A5A, project ID 0x6854 (esp-iot-solution's "HYN212" protocol, which
  acknowledges every report). The identity registers read the same in every mode.
- Pressure reads 6 (SensorLib's CST92xx driver takes the upper nibble of byte 4 for a gesture,
  so it stays below 0x10). No gesture or key reports.
- The report is live: it shows the current fingers at every read, also before an acknowledge;
  the ACK-only (0xAB in byte 0) answers between two scans are not reproduced. A lift report
  stays until acknowledged, then the report reads zeros. The CST226SE's lift report has 0x80 in
  the count byte (which SensorLib's CST226 driver skips).
- INT: a 1 ms low pulse every 10 ms while touched and one at each change.
- After the sleep command (0xD105) the chip does not acknowledge its address until reset.

## Reference drivers

- [esp-iot-solution: esp_lcd_touch_cst9220](https://github.com/espressif/esp-iot-solution/tree/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd_touch/esp_lcd_touch_cst9220)
- [SensorLib: TouchDrvCST92xx.cpp](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvCST92xx.cpp)

## Devices using it (3 families, 3 variants)

[espressif/esp_mosaico](../../../../../devices/espressif/src/esp_mosaico), [waveshare/esp32_s3_touch_amoled_2_16](../../../../../devices/waveshare/src/esp32_s3_touch_amoled_2_16), [waveshare/esp32_c6_touch_amoled_2_16](../../../../../devices/waveshare/src/esp32_c6_touch_amoled_2_16)
