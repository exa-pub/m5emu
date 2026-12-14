# PCF8563

NXP RTC, I2C, I2C address 0x51.

## For the model

- BCD time registers from 0x02 (seconds, bit 7 = VL flag). m5emu models it as BM8563 (same register map).

## Datasheets

- [Datasheet (NXP)](https://www.nxp.com/docs/en/data-sheet/PCF8563.pdf)

## Reference drivers

- [linux: rtc/rtc-pcf8563.c](https://github.com/torvalds/linux/blob/master/drivers/rtc/rtc-pcf8563.c)
- [SensorLib: src/SensorPCF8563.hpp](https://github.com/lewisxhe/SensorLib/blob/master/src/SensorPCF8563.hpp)

## Devices using it (4 families, 4 variants)

[seeed/sensecap_watcher](../../../../../devices/seeed/src/sensecap_watcher), [zectrix/s3_epaper_4_2](../../../../../devices/zectrix/src/s3_epaper_4_2), [lilygo/t_display_p4](../../../../../devices/lilygo/src/t_display_p4), [seeed/reterminal_sticky](../../../../../devices/seeed/src/reterminal_sticky)
