# BME280

Bosch Sensortec environment sensor (temperature, pressure, humidity), I2C 0x76 or 0x77; the BMP280 is the same part without humidity.

Modelled in m5emu: [mod.rs](mod.rs), with the BMP280 as a variant. No board in the catalog carries it yet.

## For the model

- Chip ID 0xD0 reads 0x60 (BME280) or 0x58 (BMP280); reset 0xE0 = 0xB6; ctrl_hum 0xF2, status 0xF3 (measuring b3, im_update b0), ctrl_meas 0xF4, config 0xF5; pressure 0xF7-0xF9 and temperature 0xFA-0xFC (20 bits, MSB first), humidity 0xFD-0xFE ([linux bmp280.h](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/iio/pressure/bmp280.h#L217-L340)).
- Calibration 0x88-0xA1 and 0xE1-0xE7, decoded and applied by the compensation formulas of the datasheet ([linux bmp280-core.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/iio/pressure/bmp280-core.c#L313-L560)).

## Known discrepancies

- The calibration words are the datasheet's example values (as remembered, a guess) and typical humidity trims; raw values are found by inverting the driver's integer compensation, so drivers read back what the host set to within a step.
- A forced measurement takes 10 ms; normal mode has fresh data whenever it is read; IIR filter and standby time do not change the data (guess).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: none: no proof runs on a device that carries it ([coverage](../../../../../docs/coverage.json)).
- E3: 2 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 2 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- [Product page (Bosch)](https://www.bosch-sensortec.com/products/environmental-sensors/humidity-sensors-bme280/)

## Reference drivers

- [linux: iio/pressure/bmp280-core.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/iio/pressure/bmp280-core.c)
