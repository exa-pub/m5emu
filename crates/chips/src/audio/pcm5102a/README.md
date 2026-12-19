# PCM5102A

Texas Instruments codec / ADC / DAC, I2S.

Modelled in m5emu: [mod.rs](mod.rs).

## For the model

- I2S stereo DAC with no control bus, so a model is an I2S sink. Linux treats the family as a codec with no registers, only an optional reset/mute GPIO ([linux pcm5102a.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/sound/soc/codecs/pcm5102a.c#L47)).
- m5emu: modelled by the generic I2S sink in [i2s_amp](../i2s_amp/mod.rs) as a stereo variant: XSMT (soft mute low, un-mute high, as on the PCM5122) switches the playback path.

## Known discrepancies

- XSMT's polarity is taken from the PCM5122 datasheet's pin table.
- The gain is taken as 0 dB (a full-scale sample is a full-scale output) and any word length is accepted.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 2 firmware proofs reached it (0 with console checks, 2 with a golden picture) on 1 device, of 3 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 1 unit test of the shared model ([i2s_amp](../i2s_amp)); none for this variant.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 2 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- [Datasheet PCM510xA (TI)](https://www.ti.com/lit/ds/symlink/pcm5102a.pdf)

## Reference drivers

- [linux pcm5102a.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/sound/soc/codecs/pcm5102a.c)

## Devices using it (1 families, 1 variants)

[raspiaudio/mangacast](../../../../../devices/raspiaudio/src/mangacast)
