# PCM5122

Texas Instruments stereo DAC with I2C control, I2C + I2S. ESPHome default I2C address 0x4D ([ESPHome](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/pcm5122/audio_dac.py#L87)); range 0x4C-0x4F from ADR pins unverified.

## For the model

- Reg 0x00 selects the page ([ESPHome pcm5122.h](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/pcm5122/pcm5122.h#L12), [linux pcm512x.h](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/sound/soc/codecs/pcm512x.h#L19)).
- Over I2C, bit 7 of the register address enables auto-increment ([linux pcm512x-i2c.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/sound/soc/codecs/pcm512x-i2c.c#L21)).
- m5emu: not modelled.

## Datasheets

- [Datasheet (TI)](https://www.ti.com/lit/ds/symlink/pcm5122.pdf)

## Reference drivers

- [linux pcm512x.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/sound/soc/codecs/pcm512x.c)
- [ESPHome pcm5122.cpp](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/pcm5122/pcm5122.cpp)

## Devices using it (1 families, 1 variants)

[futureproofhomes/satellite1](../../../../../devices/futureproofhomes/src/satellite1)
