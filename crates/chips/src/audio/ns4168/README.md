# NS4168

Nsiway amplifier, I2S.

Modelled in m5emu: [mod.rs](mod.rs).

## For the model

- I2S input class-D amplifier with no control bus: a model is an I2S TX sink (m5emu plays the Core2
  NS4168 this way).
- m5emu: modelled by the generic I2S amplifier in [i2s_amp](../i2s_amp/mod.rs): the enable pin
  switches the playback path, the strapped slot is its route.

## Known discrepancies

- The voltage thresholds by which the enable pin selects the slot are not modelled: the board names
  the slot when it puts the part on.
- The gain is taken as 0 dB (a full-scale sample is a full-scale output) and any word length is
  accepted.

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: 4 proofs reached it (2 with console checks, 3 with a golden picture) on 2 devices, of 15 on devices that carry it ([coverage](../../../../../docs/coverage.json)).
- E3: 1 unit test of the shared model ([i2s_amp](../i2s_amp)); none for this variant.
- E1: 2 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- [Nsiway-NS4168.pdf](https://github.com/profi-max/JC4827W543_4.3inch_ESP32S3_board/blob/089cad41d664e3a814077a779fd1bbe7e2fada4e/Docs/Nsiway-NS4168.pdf) (github.com copy)
- [NS4168_CN_datasheet.pdf](https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/datasheet/core/NS4168_CN_datasheet.pdf) (m5stack.oss-cn-shenzhen.aliyuncs.com copy)
