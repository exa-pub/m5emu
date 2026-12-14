# PCF8563

NXP RTC, I2C, I2C address 0x51 ([ESPHome](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/pcf8563/time.py#L22)).

Modelled in m5emu by the [BM8563 model](../bm8563/mod.rs) (same register map): [mod.rs](mod.rs).

## For the model

- 0x00-0x01 control/status, BCD time 0x02-0x08 (seconds bit 7 = VL, low voltage), alarm 0x09-0x0C, CLKOUT 0x0D, timer control 0x0E, timer 0x0F ([linux rtc-pcf8563.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/rtc/rtc-pcf8563.c#L24)).

## Known discrepancies

- See the BM8563 model: the weekday register follows the date; CLKOUT is not produced.

## Datasheets

- [Datasheet (NXP)](https://www.nxp.com/docs/en/data-sheet/PCF8563.pdf)

## Reference drivers

- [linux rtc-pcf8563.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/rtc/rtc-pcf8563.c)
- [SensorLib SensorPCF8563.hpp](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/time/pcf8563/SensorPCF8563.hpp)

## Devices using it (4 families, 4 variants)

[seeed/sensecap_watcher](../../../../../devices/seeed/src/sensecap_watcher), [zectrix/s3_epaper_4_2](../../../../../devices/zectrix/src/s3_epaper_4_2), [lilygo/t_display_p4](../../../../../devices/lilygo/src/t_display_p4), [seeed/reterminal_sticky](../../../../../devices/seeed/src/reterminal_sticky)
