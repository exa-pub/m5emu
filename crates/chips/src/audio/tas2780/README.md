# TAS2780

Texas Instruments smart amplifier, I2C + I2S/TDM. ESPHome default I2C address 0x38 ([ESPHome](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/tas2780/audio_dac.py#L48)); other strap addresses unverified.

## For the model

- Reg 0x00 selects the page (0, 1, 0xFD used); page 0: 0x01 software reset, 0x02 mode control (active / muted / shutdown) ([ESPHome tas2780.cpp](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/tas2780/tas2780.cpp#L13)).
- m5emu: not modelled.

## Datasheets

- [Datasheet (TI)](https://www.ti.com/lit/ds/symlink/tas2780.pdf)

## Reference drivers

- [ESPHome tas2780.cpp](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/tas2780/tas2780.cpp)
- [linux tas2780.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/sound/soc/codecs/tas2780.c)

## Devices using it (1 families, 1 variants)

[futureproofhomes/satellite1](../../../../../devices/futureproofhomes/src/satellite1)
