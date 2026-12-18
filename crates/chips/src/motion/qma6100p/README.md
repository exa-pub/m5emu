# QMA6100P

QST IMU / motion, I2C, I2C address 0x12 or 0x13.

## For the model

- Accelerometer. m5emu: a stub ([mod.rs](mod.rs)).
- I2C address 0x12 (AD0 low) or 0x13; WHO_AM_I register 0x00 reads 0x90 ([esp-bsp qma6100p.h](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/qma6100p/include/qma6100p.h#L21-L23), [qma6100p.c](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/qma6100p/qma6100p.c#L18)).
- Data from 0x01, range 0x0F, PWR_MGMT 0x11, NVM_LOAD 0x33 ([qma6100p.c](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/qma6100p/qma6100p.c#L18-L22)).

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [esp-bsp: components/qma6100p](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/qma6100p/qma6100p.c)

## Devices using it (1 families, 1 variants)

[cyberai/vocat](../../../../../devices/cyberai/src/vocat)
