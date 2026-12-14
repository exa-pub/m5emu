# AXP2101

X-Powers PMIC / charger / gauge, I2C, I2C address 0x34.

## For the model

- PMIC with 4 DC-DC + 11 LDO, charger and fuel gauge; chip ID register 0x03 reads 0x4A. Modelled in m5emu (Core2 v1.1+, the host-facing PowerChip trait).

## Datasheets

- [Datasheet v1.4 (whycan copy)](https://whycan.com/files/members/7106/AXP2101_Datasheet_V1.4.pdf)
- [Datasheet (Waveshare copy)](https://files.waveshare.com/wiki/common/X-power-AXP2101_SWcharge_V1.0.pdf)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [XPowersLib: src/XPowersAXP2101.tpp](https://github.com/lewisxhe/XPowersLib/blob/master/src/XPowersAXP2101.tpp)
- [M5Unified: power/AXP2101_Class.inl](https://github.com/m5stack/M5Unified/blob/master/src/utility/power/AXP2101_Class.inl)

## Devices using it (18 families, 21 variants)

[m5stack/cores3](../../../../../devices/m5stack/src/cores3), [m5stack/stackchan](../../../../../devices/m5stack/src/stackchan), [m5stack/core2](../../../../../devices/m5stack/src/core2) (option), [waveshare/esp32_p4_wifi6_touch_lcd_3_5](../../../../../devices/waveshare/src/esp32_p4_wifi6_touch_lcd_3_5), [waveshare/esp32_s3_touch_amoled_1_75](../../../../../devices/waveshare/src/esp32_s3_touch_amoled_1_75), [waveshare/esp32_s3_touch_amoled_1_8](../../../../../devices/waveshare/src/esp32_s3_touch_amoled_1_8), [waveshare/esp32_s3_touch_amoled_2_06](../../../../../devices/waveshare/src/esp32_s3_touch_amoled_2_06), [waveshare/esp32_s3_touch_amoled_2_16](../../../../../devices/waveshare/src/esp32_s3_touch_amoled_2_16), [waveshare/esp32_s3_touch_lcd_1_83](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_1_83), [waveshare/esp32_s3_touch_lcd_3_5](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_3_5), [waveshare/esp32_s3_touch_lcd_4b](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_4b), [kevin/box_2](../../../../../devices/kevin/src/box_2), [waveshare/esp32_c5_touch_lcd_3_5](../../../../../devices/waveshare/src/esp32_c5_touch_lcd_3_5), [waveshare/esp32_c6_touch_amoled_1_8](../../../../../devices/waveshare/src/esp32_c6_touch_amoled_1_8), [waveshare/esp32_c6_touch_amoled_2_06](../../../../../devices/waveshare/src/esp32_c6_touch_amoled_2_06), [waveshare/esp32_c6_touch_amoled_2_16](../../../../../devices/waveshare/src/esp32_c6_touch_amoled_2_16), [waveshare/esp32_c6_touch_lcd_1_83](../../../../../devices/waveshare/src/esp32_c6_touch_lcd_1_83), [waveshare/esp32_touch_lcd_3_5](../../../../../devices/waveshare/src/esp32_touch_lcd_3_5)
