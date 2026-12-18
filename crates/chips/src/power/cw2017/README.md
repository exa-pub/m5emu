# CW2017

CellWise fuel gauge, I2C, I2C address 0x63 ([ESPHome](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/cw2017/sensor.py#L40)).

## For the model

- Registers: 0x00 version, 0x02 cell voltage (14 bits), 0x04 state of charge, 0x08 mode (0x00 normal, 0x30 sleep), 0x0B SOC alert, 0x10 battery profile ([ESPHome cw2017.cpp](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/cw2017/cw2017.cpp#L16)).
- m5emu: modelled with its own cell ([mod.rs](mod.rs)).

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [ESPHome cw2017.cpp](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/cw2017/cw2017.cpp)

## Devices using it (1 families, 1 variants)

[folotoy/ai_passport](../../../../../devices/folotoy/src/ai_passport)
