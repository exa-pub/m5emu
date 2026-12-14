# CST820

Hynitron touch controller, I2C, I2C address 0x15.

## For the model

- Hynitron touch controller close to the CST816; the research leaves open whether one model can serve both.
- m5emu: not modelled.

## Datasheets

- [CST820B_datasheet.pdf](https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1242/CST820B_datasheet.pdf) (m5stack-doc.oss-cn-shenzhen.aliyuncs.com copy, from the research)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [SensorLib: src/TouchDrvCSTXXX.hpp](https://github.com/lewisxhe/SensorLib/blob/master/src/TouchDrvCSTXXX.hpp)
- [LovyanGFX: touch/Touch_CSTxxx.hpp](https://github.com/lovyan03/LovyanGFX/blob/master/src/lgfx/v1/touch/Touch_CSTxxx.hpp)

## Devices using it (6 families, 6 variants)

[m5stack/stopwatch](../../../../../devices/m5stack/src/stopwatch), [waveshare/esp32_s3_touch_amoled_1_32](../../../../../devices/waveshare/src/esp32_s3_touch_amoled_1_32), [waveshare/esp32_s3_touch_amoled_1_43c](../../../../../devices/waveshare/src/esp32_s3_touch_amoled_1_43c), [waveshare/esp32_s3_touch_amoled_1_8](../../../../../devices/waveshare/src/esp32_s3_touch_amoled_1_8), [waveshare/esp32_c6_touch_amoled_1_32](../../../../../devices/waveshare/src/esp32_c6_touch_amoled_1_32), [waveshare/esp32_c6_touch_amoled_1_8](../../../../../devices/waveshare/src/esp32_c6_touch_amoled_1_8)
