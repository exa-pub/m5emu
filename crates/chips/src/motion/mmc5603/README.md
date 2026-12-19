# MMC5603

MEMSIC IMU / motion, I2C, I2C address 0x30.

## For the model

- Magnetometer. m5emu: not modelled.
- I2C address 0x30 ([Adafruit_MMC56x3.h](https://github.com/adafruit/Adafruit_MMC56x3/blob/1ebfd46b75a37cf9b414067ca8cffbb6ef27c339/Adafruit_MMC56x3.h#L31), [Mixly mmc5603.py](https://github.com/mixly/Mixly_Arduino/blob/af671a5c115076833956c56b04acbfd58424205c/boards/default/micropython/build/lib/mmc5603.py#L14)).
- PRODUCT_ID register 0x39 reads 0x10 ([Adafruit](https://github.com/adafruit/Adafruit_MMC56x3/blob/1ebfd46b75a37cf9b414067ca8cffbb6ef27c339/Adafruit_MMC56x3.h#L32-L40), [Mixly](https://github.com/mixly/Mixly_Arduino/blob/af671a5c115076833956c56b04acbfd58424205c/boards/default/micropython/build/lib/mmc5603.py#L27-L37), [linux mmc5633.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/iio/magnetometer/mmc5633.c#L51)).
- Data from 0x00, temperature 0x09, STATUS 0x18, ODR 0x1A, CTRL0-2 0x1B-0x1D ([Adafruit](https://github.com/adafruit/Adafruit_MMC56x3/blob/1ebfd46b75a37cf9b414067ca8cffbb6ef27c339/Adafruit_MMC56x3.h#L41-L47)).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E0: not modelled; this directory documents the part for a future model.
- 1 proof runs on devices that carry it without a model ([catalog](../../../../../docs/catalog.md#chips)): they show only that firmware gets by without it.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [Mixly: mmc5603.py](https://github.com/mixly/Mixly_Arduino/blob/af671a5c115076833956c56b04acbfd58424205c/boards/default/micropython/build/lib/mmc5603.py) (the MixGo vendor driver)
- [Adafruit_MMC56x3](https://github.com/adafruit/Adafruit_MMC56x3/blob/1ebfd46b75a37cf9b414067ca8cffbb6ef27c339/Adafruit_MMC56x3.cpp)
- [linux: magnetometer/mmc5633.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/iio/magnetometer/mmc5633.c)

## Devices using it (2 families, 2 variants)

[labplus/mpython_v3](../../../../../devices/labplus/src/mpython_v3), [mixgo/nova](../../../../../devices/mixgo/src/nova)
