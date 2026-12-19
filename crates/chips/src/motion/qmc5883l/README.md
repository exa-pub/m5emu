# QMC5883L

QST IMU / motion, I2C, I2C address 0x0D.

## For the model

- Magnetometer. m5emu: not modelled.
- I2C address 0x0D ([SensorLib SensorQMC5883L.hpp](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/sensor/magnetometer/qmc/SensorQMC5883L.hpp#L37), [Mixly qmc5883l.py](https://github.com/mixly/Mixly_Arduino/blob/af671a5c115076833956c56b04acbfd58424205c/boards/default/micropython/build/lib/qmc5883l.py#L17)).
- CHIP_ID register 0x0D reads 0xFF ([SensorLib](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/sensor/magnetometer/qmc/SensorQMC5883L.hpp#L418-L419)).
- Data 0x00-0x05, status 0x06, temperature 0x07, control 0x09/0x0A (0x0A bit 7 = soft reset), SET/RESET period 0x0B ([SensorLib](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/sensor/magnetometer/qmc/SensorQMC5883L.hpp#L415-L417), [Mixly](https://github.com/mixly/Mixly_Arduino/blob/af671a5c115076833956c56b04acbfd58424205c/boards/default/micropython/build/lib/qmc5883l.py#L19-L26)).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E0: not modelled; this directory documents the part for a future model.
- 1 proof runs on devices that carry it without a model ([catalog](../../../../../docs/catalog.md#chips)): they show only that firmware gets by without it.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [SensorLib: SensorQMC5883L.hpp](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/sensor/magnetometer/qmc/SensorQMC5883L.hpp)
- [Mixly: qmc5883l.py](https://github.com/mixly/Mixly_Arduino/blob/af671a5c115076833956c56b04acbfd58424205c/boards/default/micropython/build/lib/qmc5883l.py)

## Devices using it (1 families, 1 variants)

[lckfb/szpi_esp32_c3](../../../../../devices/lckfb/src/szpi_esp32_c3)
