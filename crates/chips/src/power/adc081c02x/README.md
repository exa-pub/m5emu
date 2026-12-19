# ADC081C02x

Texas Instruments 8-bit ADC, I2C. Address range 0x50-0x5A from the ADR pins (unverified).

## For the model

- 8-bit I2C ADC (battery voltage). The esp-bsp Korvo-2 BSP reads the battery through an ESP32-S3 ADC channel instead ([esp-bsp esp32_s3_korvo_2.h](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/bsp/esp32_s3_korvo_2/include/bsp/esp32_s3_korvo_2.h#L157)), so firmware may never touch this part.
- m5emu: not modelled.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E0: not modelled; this directory documents the part for a future model.

## Datasheets

- [Datasheet (TI)](https://www.ti.com/lit/ds/symlink/adc081c021.pdf)

## Reference drivers

- [linux ti-adc081c.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/iio/adc/ti-adc081c.c)

## Devices using it (1 families, 1 variants)

[espressif/esp32_s3_korvo_2](../../../../../devices/espressif/src/esp32_s3_korvo_2)
