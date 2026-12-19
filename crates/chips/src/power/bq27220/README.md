# BQ27220

Texas Instruments single-cell fuel gauge, I2C, I2C address 0x55 ([SensorLib GaugeBQ27220.hpp](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/gauge/ti/GaugeBQ27220.hpp#L38), [ESPHome](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/bq27220/sensor.py#L76)).

Modelled in m5emu: [mod.rs](mod.rs) (standard commands, subcommands through the MAC buffer, its own cell or a charger's).

## For the model

- 2-byte little-endian standard commands: voltage 0x08 (mV), state of charge 0x2C (%) ([ESPHome bq27220.cpp](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/bq27220/bq27220.cpp#L16)).
- Identity: write subcommand 0x0001 (DEVICE_NUMBER) to 0x00, read 0x0220 from the MAC data at 0x40 ([ESPHome bq27220.cpp](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/bq27220/bq27220.cpp#L23), [SensorLib GaugeBQ27220.hpp](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/gauge/ti/GaugeBQ27220.hpp#L1381)).

## Known discrepancies

- Firmware and hardware versions are made up (guess).
- Security starts sealed; the default unseal key (0x0414 then 0x3672, SensorLib `unsealDevice`) unseals, two 0xFFFF words then give full access (an unprogrammed full-access key, guess).
- Data memory writes are accepted and ignored; cycle count 0, state of health 100 %.
- 0x14 (average current) reads the present current.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 14 firmware proofs reached it (13 with console checks, 14 with a golden picture) on 10 devices, of 26 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 4 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 4 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- [Datasheet (TI)](https://www.ti.com/lit/ds/symlink/bq27220.pdf)

## Reference drivers

- [SensorLib GaugeBQ27220.hpp](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/gauge/ti/GaugeBQ27220.hpp)
- [ESPHome bq27220.cpp](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/bq27220/bq27220.cpp)
- [M5Unified BQ27220_Class.inl](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/power/BQ27220_Class.inl)

## Devices using it (8 families, 9 variants)

[espressif/esp_vocat](../../../../../devices/espressif/src/esp_vocat), [espressif/esp_mosaico](../../../../../devices/espressif/src/esp_mosaico), [cyberai/vocat](../../../../../devices/cyberai/src/vocat), [waveshare/esp32_s3_touch_lcd_1_85](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_1_85), [waveshare/esp32_s3_touch_lcd_7c](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_7c), [lilygo/t_display_p4](../../../../../devices/lilygo/src/t_display_p4), [seeed/reterminal_sticky](../../../../../devices/seeed/src/reterminal_sticky), [waveshare/esp32_c5_touch_lcd_1_69](../../../../../devices/waveshare/src/esp32_c5_touch_lcd_1_69)
