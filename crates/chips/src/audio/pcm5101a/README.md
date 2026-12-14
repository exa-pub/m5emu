# PCM5101A

Texas Instruments codec / ADC / DAC, I2S.

Modelled in m5emu: [mod.rs](mod.rs).

## For the model

- I2S stereo DAC with no control bus, so a model is an I2S sink. Linux treats the family as a codec with no registers, only an optional reset/mute GPIO ([linux pcm5102a.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/sound/soc/codecs/pcm5102a.c#L47)).
- m5emu: modelled by the generic I2S sink in [i2s_amp](../i2s_amp/mod.rs) as a stereo variant: XSMT (soft mute low, un-mute high, as on the PCM5122) switches the playback path.

## Known discrepancies

- XSMT's polarity is taken from the PCM5122 datasheet's pin table.
- The gain is taken as 0 dB (a full-scale sample is a full-scale output) and any word length is accepted.

## Datasheets

- [Datasheet PCM510xA (TI)](https://www.ti.com/lit/ds/symlink/pcm5102a.pdf)

## Reference drivers

- [linux pcm5102a.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/sound/soc/codecs/pcm5102a.c)

## Devices using it (2 families, 3 variants)

[waveshare/esp32_s3_touch_lcd_1_46](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_1_46), [waveshare/esp32_s3_touch_lcd_1_85](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_1_85)
