# LTR-553ALS

Lite-On environment / light sensor, I2C, I2C address 0x23.

## For the model

- Ambient light and proximity (CoreS3). m5emu: not modelled.
- I2C address 0x23 ([SensorLib SensorLTR553.hpp](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/sensor/light_sensor/SensorLTR553.hpp#L38), [Mixly ltr553als.py](https://github.com/mixly/Mixly_Arduino/blob/af671a5c115076833956c56b04acbfd58424205c/boards/default/micropython/build/lib/ltr553als.py#L16)).
- ALS_CONTR 0x80, PS_CONTR 0x81, PS_LED 0x82, PS_N_PULSES 0x83, PS rate 0x84, ALS rate 0x85, PART_ID 0x86, MANUFAC_ID 0x87, ALS data 0x88, STATUS 0x8C ([SensorLib](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/sensor/light_sensor/SensorLTR553.hpp#L567-L585), [Mixly](https://github.com/mixly/Mixly_Arduino/blob/af671a5c115076833956c56b04acbfd58424205c/boards/default/micropython/build/lib/ltr553als.py#L17-L25)).
- MANUFAC_ID reads 0x05 ([Mixly](https://github.com/mixly/Mixly_Arduino/blob/af671a5c115076833956c56b04acbfd58424205c/boards/default/micropython/build/lib/ltr553als.py#L47)). PART_ID value is (unverified); Linux knows the related LTR-559 as 0x9 in the high nibble ([ltr501.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/iio/light/ltr501.c#L1272-L1273)).

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [SensorLib: SensorLTR553.hpp](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/sensor/light_sensor/SensorLTR553.hpp)
- [linux: light/ltr501.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/iio/light/ltr501.c)

## Devices using it (4 families, 4 variants)

[m5stack/cores3](../../../../../devices/m5stack/src/cores3), [m5stack/stackchan](../../../../../devices/m5stack/src/stackchan), [lilygo/t_display_s3_pro_mvsr_lora](../../../../../devices/lilygo/src/t_display_s3_pro_mvsr_lora), [mixgo/nova](../../../../../devices/mixgo/src/nova)
