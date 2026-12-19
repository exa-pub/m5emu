# TLV320AIC3104

Texas Instruments codec, I2C + I2S, I2C address 0x18 (datasheet SLAS510G §10.3: "responds to the I2C address of 0011000").

Modelled in m5emu: [mod.rs](mod.rs).

## For the model

- Linux handles it as a model of the AIC3x driver ([linux tlv320aic3x-i2c.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/sound/soc/codecs/tlv320aic3x-i2c.c#L24)); reg 0 selects the page ([linux tlv320aic3x.h](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/sound/soc/codecs/tlv320aic3x.h#L29)).
- m5emu: modelled in [mod.rs](mod.rs): page 0 with the datasheet's (SLAS510G) reset values, the software reset, DAC data paths, interface format, DAC and ADC power, mutes, volumes, PGA gains, MIC1/LINE1 input levels, the DAC routing, level, mute and power of the headphone or line drivers (the pair the board uses is given at construction) and the module power status. I2C address 0x18 per the datasheet (§10.3).

## Known discrepancies

- The analog output volume is taken as 0.5 dB per step (the datasheet table drifts to -45.2 dB at 90).
- Only MIC1/LINE1 feed the PGAs; MIC2/LINE2, the bypass paths, HPxCOM, AGC, PLL, filters and headset detection are stored, not modelled; register access auto-increments within a page.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), baseline of the phase-1 audit (2026-12-19):

- E4: 2 firmware proofs (2 with console checks, 0 with a golden picture) on 1 device that carry it ([catalog](../../../../../docs/catalog.md#chips)). Not instrumented: a proof may never address the chip, and goldens were recorded from the emulator.
- E3: 2 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 2 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- [Datasheet (TI)](https://www.ti.com/lit/ds/symlink/tlv320aic3104.pdf)

## Reference drivers

- [linux tlv320aic3x.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/sound/soc/codecs/tlv320aic3x.c)

## Devices using it (1 families, 1 variants)

[seeed/respeaker_xvf3800](../../../../../devices/seeed/src/respeaker_xvf3800)
