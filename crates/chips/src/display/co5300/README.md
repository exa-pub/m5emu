# CO5300

Chipone AMOLED display controller, QSPI (also SPI, MIPI-DSI per esp-iot-solution). Modelled in
[mod.rs](mod.rs) with the shared DCS model ([dcs.rs](../dcs.rs)) on QSPI: the opcode header, WRDISBV
brightness of the emissive glass (00h after reset), glass windows 466x466, 410x502, 368x448,
480x480.

## For the model

- QSPI framing: each transfer starts with a 32-bit word `opcode<<24 | cmd<<8`; opcode 0x02 writes a
  command, 0x32 writes pixels on four lines, 0x03 reads ([driver](https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd/esp_lcd_co5300/esp_lcd_co5300_spi.c#L23)).
- Frame memory inside; panel sizes differ by board: 466x466 timing in esp-iot-solution, 502x410 in
  LovyanGFX ([LovyanGFX](https://github.com/lovyan03/LovyanGFX/blob/6b09d5c3bec906ad1b4b736ef5bb0060f097cdf9/src/lgfx/v1/panel/Panel_CO5300.hpp#L43)), 480x480 maximum in Arduino_GFX ([Arduino_GFX](https://github.com/moononournation/Arduino_GFX/blob/e787ef37cb1549b22b0c96a89e13be27f2fab4ec/src/display/Arduino_CO5300.h#L7)). Deep standby is
  command 0x4F with 0x01.
- m5emu: modelled.

## Known discrepancies

Guesses of the model:

- The RAM size (480 x 512) is a guess that holds every window the drivers address.
- RDDID reads 00h.
- Reads over QSPI answer right after the header, without the serial interface's dummy clock.
- MADCTL's bit 4 does nothing (datasheet p. 172: don't care). Waveshare's Arduino library for the
  ESP32-C6-Touch-AMOLED-2.16 sends 30h where its other code sends A0h for the same picture and
  touch: either the bit turns the rows after all, or that library's picture is mirrored.
- Opcode 12h (pixels on one line) is taken like 32h.

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: 33 proofs reached it (33 with console checks, 33 with a golden picture) on 14 devices, of 33 on devices that carry it ([coverage](../../../../../docs/coverage.json)).
- E3: 2 unit tests here; not reviewed whether their expected values come from the datasheet or from the model.
- E3 (robustness): `tests/fuzz.rs` sends it any command and data stream without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 5 entries under [Known discrepancies](#known-discrepancies).
- E5 ([driver oracle](../../../../../tests/driver-oracle/README.md), nightly): esp_lcd draws in
  eight orientations.

## Datasheets

- [CO5300_Datasheet.pdf](https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1242/CO5300_Datasheet.pdf) (m5stack-doc.oss-cn-shenzhen.aliyuncs.com copy)
- [CO5300 datasheet V0.00 (Espressif copy)](https://dl.espressif.com/AE/esp-iot-solution/CO5300_Datasheet_V0.00.pdf)

## Reference drivers

- [esp-iot-solution: esp_lcd_co5300](https://github.com/espressif/esp-iot-solution/tree/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd/esp_lcd_co5300)
- [Arduino_GFX: Arduino_CO5300.cpp](https://github.com/moononournation/Arduino_GFX/blob/e787ef37cb1549b22b0c96a89e13be27f2fab4ec/src/display/Arduino_CO5300.cpp)
- [M5GFX: Panel_CO5300.hpp](https://github.com/m5stack/M5GFX/blob/504242a08f9f0518455596316cd83e92c66aeb10/src/lgfx/v1/panel/Panel_CO5300.hpp)
