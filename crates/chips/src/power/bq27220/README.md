# BQ27220

Texas Instruments PMIC / charger / gauge, I2C, I2C address 0x55.

## For the model

- Single-cell fuel gauge, 2-byte standard commands (voltage 0x08, SOC 0x2C).
- m5emu: not modelled.

## Datasheets

- [Datasheet (TI)](https://www.ti.com/lit/ds/symlink/bq27220.pdf)

## Reference drivers

- [esp-iot-solution: battery_fuel_gauge/bq27220](https://github.com/espressif/esp-iot-solution/tree/master/components/sensors/battery_fuel_gauge/bq27220)
- [SensorLib: src/GaugeBQ27220.hpp](https://github.com/lewisxhe/SensorLib/blob/master/src/GaugeBQ27220.hpp)
- [M5Unified: power/BQ27220_Class.inl](https://github.com/m5stack/M5Unified/blob/master/src/utility/power/BQ27220_Class.inl)
- [linux: supply/bq27xxx_battery.c](https://github.com/torvalds/linux/blob/master/drivers/power/supply/bq27xxx_battery.c)

## Devices using it (8 families, 9 variants)

[espressif/esp_vocat](../../../../../devices/espressif/src/esp_vocat), [espressif/esp_mosaico](../../../../../devices/espressif/src/esp_mosaico), [cyberai/vocat](../../../../../devices/cyberai/src/vocat), [waveshare/esp32_s3_touch_lcd_1_85](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_1_85), [waveshare/esp32_s3_touch_lcd_7c](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_7c), [lilygo/t_display_p4](../../../../../devices/lilygo/src/t_display_p4), [seeed/reterminal_sticky](../../../../../devices/seeed/src/reterminal_sticky), [waveshare/esp32_c5_touch_lcd_1_69](../../../../../devices/waveshare/src/esp32_c5_touch_lcd_1_69)
