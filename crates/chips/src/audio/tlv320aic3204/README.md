# TLV320AIC3204

Texas Instruments stereo codec, I2C + I2S, I2C address 0x18 ([ESPHome aic3204](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/aic3204/audio_dac.py#L23)).

Modelled in m5emu: [mod.rs](mod.rs).

## For the model

- Paged registers: reg 0 of every page selects the page ([ESPHome aic3204.h](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/aic3204/aic3204.h#L13), [linux tlv320aic32x4.h](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/sound/soc/codecs/tlv320aic32x4.h#L28)).
- m5emu: modelled in [mod.rs](mod.rs): pages 0 and 1 with the reset values of the Application Reference Guide [SLAA557](https://www.ti.com/lit/ml/slaa557/slaa557.pdf), the software reset, and both paths decoded from divider power, interface format, DAC/ADC power, mutes and volumes, analog power, output driver power, routing and gains, and MICPGA volumes; the driver pair the board uses is given at construction.

## Known discrepancies

- The MICPGA input routing (P1_R52-57) is taken as connected.
- PLL, processing blocks and coefficient RAM, AGC, DRC and beep generator are stored, not modelled; register access auto-increments within a page.

## Datasheets

- [Datasheet (TI)](https://www.ti.com/lit/ds/symlink/tlv320aic3204.pdf)
- [TLV320AIC3204](https://www.ti.com/product/TLV320AIC3204) (official, from the research)

## Reference drivers

- [ESPHome aic3204.cpp](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/aic3204/aic3204.cpp)
- [linux tlv320aic32x4.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/sound/soc/codecs/tlv320aic32x4.c)

## Devices using it (2 families, 3 variants)

[nabucasa/home_assistant_voice_pe](../../../../../devices/nabucasa/src/home_assistant_voice_pe), [seeed/respeaker_lite](../../../../../devices/seeed/src/respeaker_lite)
