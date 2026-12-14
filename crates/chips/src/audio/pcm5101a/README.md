# PCM5101A

Texas Instruments codec / ADC / DAC, I2S.

## For the model

- Plain I2S stereo DAC in hardware mode: no control bus, so a model is an I2S sink.
- m5emu: not modelled.

## Datasheets

- [Datasheet PCM510xA (TI)](https://www.ti.com/lit/ds/symlink/pcm5102a.pdf)

## Reference drivers

- [linux: codecs/pcm5102a.c](https://github.com/torvalds/linux/blob/master/sound/soc/codecs/pcm5102a.c)

## Devices using it (2 families, 3 variants)

[waveshare/esp32_s3_touch_lcd_1_46](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_1_46), [waveshare/esp32_s3_touch_lcd_1_85](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_1_85)
