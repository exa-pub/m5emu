# SY6970

Silergy switch-mode charger, I2C, I2C address 0x6A ([XPowersLib SY6970Constants.h](https://github.com/lewisxhe/XPowersLib/blob/17132a58605034281a47c4015f0d4fe08de5ac57/src/REG/SY6970Constants.h#L32), [ESPHome](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/sy6970/__init__.py#L73)).

## For the model

- BQ25896-like map (XPowersLib keeps both; the BQ25896 sits at 0x6B). Reg 0x14 bits 5:3 are the part number: 001 = SY6970, 000 = BQ25896 ([ESPHome sy6970.cpp](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/sy6970/sy6970.cpp#L14)).
- m5emu: not modelled.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [XPowersLib PowersSY6970.tpp](https://github.com/lewisxhe/XPowersLib/blob/17132a58605034281a47c4015f0d4fe08de5ac57/src/PowersSY6970.tpp)
- [ESPHome sy6970.cpp](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/sy6970/sy6970.cpp)

## Devices using it (2 families, 2 variants)

[lilygo/t_cameraplus_s3](../../../../../devices/lilygo/src/t_cameraplus_s3), [lilygo/t_display_s3_pro_mvsr_lora](../../../../../devices/lilygo/src/t_display_s3_pro_mvsr_lora)
