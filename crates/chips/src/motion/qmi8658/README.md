# QMI8658

QST IMU / motion, I2C, I2C address 0x6B or 0x6A.

Modelled in m5emu: [mod.rs](mod.rs) (accelerometer, gyroscope, temperature, sample counter, CTRL9
handshake).

## For the model

- 6-axis IMU.
- I2C address 0x6B or 0x6A ([SensorLib SensorQMI8658.hpp](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/sensor/imu/qmi8658/SensorQMI8658.hpp#L39-L40)). Which SA0 level selects which is
  (unverified): SensorLib calls 0x6B "L" and 0x6A "H".
- WHO_AM_I register 0x00 reads 0x05; REVISION 0x01 ([SensorQMI8658_Reg.hpp](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/sensor/imu/qmi8658/SensorQMI8658_Reg.hpp#L39-L55)).
- Soft reset: write 0xB0 to RESET 0x60; the chip NACKs for a moment, then RST_RESULT 0x4D bit 7 is
  set; drivers then set CTRL1 0x02 bit 6 (address auto-increment) ([SensorQMI8658.cpp](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/sensor/imu/qmi8658/SensorQMI8658.cpp#L298-L316),
  [Reg.hpp](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/sensor/imu/qmi8658/SensorQMI8658_Reg.hpp#L398-L407)).
- CTRL7 0x08 enables sensors, CTRL9 0x0A takes host commands, STATUS0 0x2E, accel data from 0x35
  ([Reg.hpp](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/sensor/imu/qmi8658/SensorQMI8658_Reg.hpp#L174-L331)).

## Known discrepancies

- Not modelled: the motion engine (tap, pedometer, any/no/significant motion), wake on motion,
  calibration on demand, the INT pins, the sensors' turn-on times, the NACK while resetting.
- STATUSINT bit 0 shows new data where the datasheet has the level of INT2 (guess).
- BE (set at reset) does not change the byte order on I2C, against the datasheet: every driver
  decodes little-endian with it set (guess).
- The data-ready bits clear when the data registers are read (guess).
- The firmware version and USID after COPY_USID are made up (guess).

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: 35 proofs reached it (13 with console checks, 33 with a golden picture) on 26 devices, of 94 on devices that carry it ([coverage](../../../../../docs/coverage.json)).
- E3: 5 unit tests here; not reviewed whether their expected values come from the datasheet or from the model.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 5 entries under [Known discrepancies](#known-discrepancies).
- E5 ([driver oracle](../../../../../tests/driver-oracle/README.md), nightly): SensorLib reads
  every range, the output rate, the FIFO and the self-tests.

## Datasheets

- [QMI8658A datasheet rev A (Waveshare copy)](https://files.waveshare.com/upload/5/5f/QMI8658A_Datasheet_Rev_A.pdf)

## Reference drivers

- [SensorLib: SensorQMI8658.cpp](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/sensor/imu/qmi8658/SensorQMI8658.cpp)
- [Mixly: qmi8658.py](https://github.com/mixly/Mixly_Arduino/blob/af671a5c115076833956c56b04acbfd58424205c/boards/default/micropython/build/lib/qmi8658.py)
