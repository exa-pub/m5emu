# SPD2010

Solomon Systech display controller with integrated touch, QSPI. The touch part (I2C 0x53) is modelled
in [touch.rs](touch.rs), compiled as `chips::touch::spd2010`; the display part is [mod.rs](mod.rs).

## For the model

- QSPI framing: each transfer starts with a 32-bit word `opcode<<24 | cmd<<8`; opcode 0x02 writes a command, 0x32 writes pixels on four lines, 0x0B reads ([driver](https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd/esp_lcd_spd2010/esp_lcd_spd2010.c#L23)).
- Vendor pages selected with `FF 20 10 xx` ([driver](https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd/esp_lcd_spd2010/esp_lcd_spd2010.c#L27)). 412x412 per Arduino_GFX ([Arduino_GFX](https://github.com/moononournation/Arduino_GFX/blob/e787ef37cb1549b22b0c96a89e13be27f2fab4ec/src/display/Arduino_SPD2010.h#L6)).
- Touch on I2C 0x53 ([esp-iot-solution](https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd_touch/esp_lcd_touch_spd2010/include/esp_lcd_touch_spd2010.h#L31)).
- m5emu: touch modelled (BIOS/CPU/point-mode states, status, packets, clear); the display is a QSPI DCS panel spec ([mod.rs](mod.rs)) with its vendor pages kept apart.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 5 firmware proofs reached it (4 with console checks, 5 with a golden picture) on 2 devices, of 5 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 2 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 3 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- [SPD2010 datasheet 0.50 (Espressif copy)](https://dl.espressif.com/AE/esp-iot-solution/SPD2010_L-WEA2010_0.50.pdf)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Known discrepancies

Guesses of the touch model:

- After reset the chip is in BIOS with TINT low; the CPU start brings it to the CPU state with
  TINT low again, touch start to running.
- A packet is made per 10 ms scan while touched and once at a lift, with weight 0 for the
  lifted finger; TINT is low while a packet waits and until the host clears it; every packet
  is done in one part (status 0x82).
- Header bytes read 0, a finger's weight 0x20; the version bytes and the byte order of the IC
  name ("2010", "SPD") are not known. No gesture packets.

## Reference drivers

- [esp-iot-solution: esp_lcd_spd2010](https://github.com/espressif/esp-iot-solution/tree/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd/esp_lcd_spd2010)
- [esp-iot-solution: esp_lcd_touch_spd2010](https://github.com/espressif/esp-iot-solution/tree/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd_touch/esp_lcd_touch_spd2010)
- [Arduino_GFX: Arduino_SPD2010.cpp](https://github.com/moononournation/Arduino_GFX/blob/e787ef37cb1549b22b0c96a89e13be27f2fab4ec/src/display/Arduino_SPD2010.cpp)

## Devices using it (2 families, 2 variants)

[seeed/sensecap_watcher](../../../../../devices/seeed/src/sensecap_watcher), [waveshare/esp32_s3_touch_lcd_1_46](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_1_46)
