# QMI8658

QST IMU / motion, I2C, I2C address 0x6B or 0x6A.

Modelled in m5emu: [mod.rs](mod.rs) (accelerometer, gyroscope, temperature, sample counter, CTRL9 handshake).

## For the model

- 6-axis IMU.
- I2C address 0x6B or 0x6A ([SensorLib SensorQMI8658.hpp](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/sensor/imu/qmi8658/SensorQMI8658.hpp#L39-L40)). Which SA0 level selects which is (unverified): SensorLib calls 0x6B "L" and 0x6A "H".
- WHO_AM_I register 0x00 reads 0x05; REVISION 0x01 ([SensorQMI8658_Reg.hpp](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/sensor/imu/qmi8658/SensorQMI8658_Reg.hpp#L39-L55)).
- Soft reset: write 0xB0 to RESET 0x60; the chip NACKs for a moment, then RST_RESULT 0x4D bit 7 is set; drivers then set CTRL1 0x02 bit 6 (address auto-increment) ([SensorQMI8658.cpp](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/sensor/imu/qmi8658/SensorQMI8658.cpp#L298-L316), [Reg.hpp](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/sensor/imu/qmi8658/SensorQMI8658_Reg.hpp#L398-L407)).
- CTRL7 0x08 enables sensors, CTRL9 0x0A takes host commands, STATUS0 0x2E, accel data from 0x35 ([Reg.hpp](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/sensor/imu/qmi8658/SensorQMI8658_Reg.hpp#L174-L331)).

## Known discrepancies

- Not modelled: FIFO (reads empty), the motion engine (tap, pedometer, any/no/significant motion), self-test and calibration results, the INT pins, the NACK while resetting.
- CTRL1 resets to 0x20 (BE set, no address auto-increment) (guess); BE does not change the byte order on I2C, as every driver decodes little-endian with it set (guess).
- The data-ready bits clear when the data registers are read (guess).
- REVISION reads 0x7C, and the firmware version and USID after COPY_USID are made up (guess).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 35 firmware proofs reached it (13 with console checks, 33 with a golden picture) on 26 devices, of 94 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 3 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 4 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- [QMI8658A datasheet rev A (Waveshare copy)](https://files.waveshare.com/upload/5/5f/QMI8658A_Datasheet_Rev_A.pdf)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [SensorLib: SensorQMI8658.cpp](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/sensor/imu/qmi8658/SensorQMI8658.cpp)
- [Mixly: qmi8658.py](https://github.com/mixly/Mixly_Arduino/blob/af671a5c115076833956c56b04acbfd58424205c/boards/default/micropython/build/lib/qmi8658.py)

## Devices using it (30 families, 35 variants)

[alientek/atk_dnesp32s3_box](../../../../../devices/alientek/src/atk_dnesp32s3_box), [cyberai/vocat](../../../../../devices/cyberai/src/vocat), [labplus/mpython_v3](../../../../../devices/labplus/src/mpython_v3), [lckfb/szpi_esp32_s3](../../../../../devices/lckfb/src/szpi_esp32_s3), [rymcu/bigsmart](../../../../../devices/rymcu/src/bigsmart), [waveshare/esp32_s3_epaper_3_97](../../../../../devices/waveshare/src/esp32_s3_epaper_3_97), [waveshare/esp32_s3_rgb_matrix](../../../../../devices/waveshare/src/esp32_s3_rgb_matrix), [waveshare/esp32_s3_touch_amoled_1_75](../../../../../devices/waveshare/src/esp32_s3_touch_amoled_1_75), [waveshare/esp32_s3_touch_amoled_1_8](../../../../../devices/waveshare/src/esp32_s3_touch_amoled_1_8), [waveshare/esp32_s3_touch_amoled_2_06](../../../../../devices/waveshare/src/esp32_s3_touch_amoled_2_06), [waveshare/esp32_s3_touch_amoled_2_16](../../../../../devices/waveshare/src/esp32_s3_touch_amoled_2_16), [waveshare/esp32_s3_touch_lcd_1_46](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_1_46), [waveshare/esp32_s3_touch_lcd_1_54](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_1_54), [waveshare/esp32_s3_touch_lcd_1_83](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_1_83), [waveshare/esp32_s3_touch_lcd_1_85](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_1_85), [waveshare/esp32_s3_touch_lcd_3_49](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_3_49), [waveshare/esp32_s3_touch_lcd_3_5](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_3_5), [waveshare/esp32_s3_touch_lcd_4b](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_4b), [lckfb/szpi_esp32_c3](../../../../../devices/lckfb/src/szpi_esp32_c3), [waveshare/esp32_c5_touch_lcd_1_69](../../../../../devices/waveshare/src/esp32_c5_touch_lcd_1_69), [waveshare/esp32_c5_touch_lcd_2_8](../../../../../devices/waveshare/src/esp32_c5_touch_lcd_2_8), [waveshare/esp32_c5_touch_lcd_3_5](../../../../../devices/waveshare/src/esp32_c5_touch_lcd_3_5), [waveshare/esp32_c6_lcd_1_69](../../../../../devices/waveshare/src/esp32_c6_lcd_1_69), [waveshare/esp32_c6_touch_amoled_1_43](../../../../../devices/waveshare/src/esp32_c6_touch_amoled_1_43), [waveshare/esp32_c6_touch_amoled_1_8](../../../../../devices/waveshare/src/esp32_c6_touch_amoled_1_8), [waveshare/esp32_c6_touch_amoled_2_06](../../../../../devices/waveshare/src/esp32_c6_touch_amoled_2_06), [waveshare/esp32_c6_touch_amoled_2_16](../../../../../devices/waveshare/src/esp32_c6_touch_amoled_2_16), [waveshare/esp32_c6_touch_lcd_1_54](../../../../../devices/waveshare/src/esp32_c6_touch_lcd_1_54), and 2 more: see [the catalog](../../../../../docs/catalog.md).
