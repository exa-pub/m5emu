# PCM5102A

Texas Instruments codec / ADC / DAC, I2S.

## For the model

- I2S stereo DAC with no control bus, so a model is an I2S sink. Linux treats the family as a codec with no registers, only an optional reset/mute GPIO ([linux pcm5102a.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/sound/soc/codecs/pcm5102a.c#L47)).
- m5emu: not modelled.

## Datasheets

- [Datasheet PCM510xA (TI)](https://www.ti.com/lit/ds/symlink/pcm5102a.pdf)

## Reference drivers

- [linux pcm5102a.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/sound/soc/codecs/pcm5102a.c)

## Devices using it (1 families, 1 variants)

[raspiaudio/mangacast](../../../../../devices/raspiaudio/src/mangacast)
