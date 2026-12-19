# MXC6655XA

MEMSIC IMU / motion, I2C, I2C address 0x15.

## For the model

- Accelerometer. m5emu: not modelled.
- I2C address 0x15 ([Mixly mxc6655xa.py](https://github.com/mixly/Mixly_Arduino/blob/af671a5c115076833956c56b04acbfd58424205c/boards/default/micropython/build/lib/mxc6655xa.py#L15)).
- DEVICE_ID register 0x0E; Mixly expects 0x02 ([Mixly](https://github.com/mixly/Mixly_Arduino/blob/af671a5c115076833956c56b04acbfd58424205c/boards/default/micropython/build/lib/mxc6655xa.py#L18-L46)); Linux reads it but does not check it ([mxc4005.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/iio/accel/mxc4005.c#L44)).
- Register map of the MXC4005 family: INT_CLR 0x00/0x01, X/Y/Z out 0x03-0x08 ([mxc4005.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/iio/accel/mxc4005.c#L22-L37), MXC6655 listed at [L565-L573](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/iio/accel/mxc4005.c#L565-L573)).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E0: not modelled; this directory documents the part for a future model.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [Mixly: mxc6655xa.py](https://github.com/mixly/Mixly_Arduino/blob/af671a5c115076833956c56b04acbfd58424205c/boards/default/micropython/build/lib/mxc6655xa.py) (the MixGo vendor driver)
- [linux: accel/mxc4005.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/iio/accel/mxc4005.c)

## Devices using it (1 families, 1 variants)

[mixgo/nova](../../../../../devices/mixgo/src/nova)
