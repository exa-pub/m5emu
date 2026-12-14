# TLV320AIC3104

Texas Instruments codec, I2C + I2S, I2C address 0x18 (unverified, not in the drivers checked).

## For the model

- Linux handles it as a model of the AIC3x driver ([linux tlv320aic3x-i2c.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/sound/soc/codecs/tlv320aic3x-i2c.c#L24)); reg 0 selects the page ([linux tlv320aic3x.h](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/sound/soc/codecs/tlv320aic3x.h#L29)).
- m5emu: not modelled.

## Datasheets

- [Datasheet (TI)](https://www.ti.com/lit/ds/symlink/tlv320aic3104.pdf)

## Reference drivers

- [linux tlv320aic3x.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/sound/soc/codecs/tlv320aic3x.c)

## Devices using it (1 families, 1 variants)

[seeed/respeaker_xvf3800](../../../../../devices/seeed/src/respeaker_xvf3800)
