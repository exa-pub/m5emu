# TLV320AIC3204

Texas Instruments codec / ADC / DAC, I2C + I2S, I2C address 0x18.

## For the model

- Stereo codec with paged registers (page select at register 0).
- m5emu: not modelled.

## Datasheets

- [Datasheet (TI)](https://www.ti.com/lit/ds/symlink/tlv320aic3204.pdf)
- [TLV320AIC3204](https://www.ti.com/product/TLV320AIC3204) (official, from the research)

## Reference drivers

- [linux: codecs/tlv320aic32x4.c](https://github.com/torvalds/linux/blob/master/sound/soc/codecs/tlv320aic32x4.c)

## Devices using it (2 families, 3 variants)

[nabucasa/home_assistant_voice_pe](../../../../../devices/nabucasa/src/home_assistant_voice_pe), [seeed/respeaker_lite](../../../../../devices/seeed/src/respeaker_lite)
