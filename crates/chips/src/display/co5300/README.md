# CO5300

Chipone AMOLED display controller, QSPI (also SPI, MIPI-DSI per esp-iot-solution). Modelled in [mod.rs](mod.rs) with the shared DCS model ([dcs.rs](../dcs.rs)) on QSPI: the opcode header, WRDISBV brightness of the emissive glass (00h after reset), glass windows 466x466, 410x502, 368x448, 480x480. Runs the xiaozhi v2.6.0 firmware of the Waveshare AMOLED 1.8 V2.

## For the model

- QSPI framing: each transfer starts with a 32-bit word `opcode<<24 | cmd<<8`; opcode 0x02 writes a command, 0x32 writes pixels on four lines, 0x03 reads ([driver](https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd/esp_lcd_co5300/esp_lcd_co5300_spi.c#L23)).
- Frame memory inside; panel sizes differ by board: 466x466 timing in esp-iot-solution, 502x410 in LovyanGFX ([LovyanGFX](https://github.com/lovyan03/LovyanGFX/blob/6b09d5c3bec906ad1b4b736ef5bb0060f097cdf9/src/lgfx/v1/panel/Panel_CO5300.hpp#L43)), 480x480 maximum in Arduino_GFX ([Arduino_GFX](https://github.com/moononournation/Arduino_GFX/blob/e787ef37cb1549b22b0c96a89e13be27f2fab4ec/src/display/Arduino_CO5300.h#L7)). Deep standby is command 0x4F with 0x01.
- m5emu: modelled.

## Known discrepancies

Guesses of the model:

- The RAM size (480 x 512) is a guess that holds every window the drivers address.
- RDDID reads 00h.
- Reads over QSPI answer right after the header, without the serial interface's dummy clock.
- Opcode 12h (pixels on one line) is taken like 32h.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 32 firmware proofs reached it (14 with console checks, 32 with a golden picture) on 14 devices, of 32 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 2 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any command and data stream without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 4 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- [CO5300_Datasheet.pdf](https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1242/CO5300_Datasheet.pdf) (m5stack-doc.oss-cn-shenzhen.aliyuncs.com copy, from the research)
- [CO5300 datasheet V0.00 (Espressif copy)](https://dl.espressif.com/AE/esp-iot-solution/CO5300_Datasheet_V0.00.pdf)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [esp-iot-solution: esp_lcd_co5300](https://github.com/espressif/esp-iot-solution/tree/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd/esp_lcd_co5300)
- [Arduino_GFX: Arduino_CO5300.cpp](https://github.com/moononournation/Arduino_GFX/blob/e787ef37cb1549b22b0c96a89e13be27f2fab4ec/src/display/Arduino_CO5300.cpp)
- [M5GFX: Panel_CO5300.hpp](https://github.com/m5stack/M5GFX/blob/504242a08f9f0518455596316cd83e92c66aeb10/src/lgfx/v1/panel/Panel_CO5300.hpp)

## Devices using it (13 families, 13 variants)

[m5stack/stopwatch](../../../../../devices/m5stack/src/stopwatch), [espressif/esp_mosaico](../../../../../devices/espressif/src/esp_mosaico), [waveshare/esp32_s3_touch_amoled_1_32](../../../../../devices/waveshare/src/esp32_s3_touch_amoled_1_32), [waveshare/esp32_s3_touch_amoled_1_43c](../../../../../devices/waveshare/src/esp32_s3_touch_amoled_1_43c), [waveshare/esp32_s3_touch_amoled_1_75](../../../../../devices/waveshare/src/esp32_s3_touch_amoled_1_75), [waveshare/esp32_s3_touch_amoled_1_8](../../../../../devices/waveshare/src/esp32_s3_touch_amoled_1_8), [waveshare/esp32_s3_touch_amoled_2_06](../../../../../devices/waveshare/src/esp32_s3_touch_amoled_2_06), [waveshare/esp32_s3_touch_amoled_2_16](../../../../../devices/waveshare/src/esp32_s3_touch_amoled_2_16), [waveshare/esp32_c6_touch_amoled_1_32](../../../../../devices/waveshare/src/esp32_c6_touch_amoled_1_32), [waveshare/esp32_c6_touch_amoled_1_43](../../../../../devices/waveshare/src/esp32_c6_touch_amoled_1_43), [waveshare/esp32_c6_touch_amoled_1_8](../../../../../devices/waveshare/src/esp32_c6_touch_amoled_1_8), [waveshare/esp32_c6_touch_amoled_2_06](../../../../../devices/waveshare/src/esp32_c6_touch_amoled_2_06), [waveshare/esp32_c6_touch_amoled_2_16](../../../../../devices/waveshare/src/esp32_c6_touch_amoled_2_16)
