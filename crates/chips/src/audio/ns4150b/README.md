# NS4150B

Nsiway amplifier, analog (GPIO enable).

Modelled in m5emu: [mod.rs](mod.rs).

## For the model

- Analog amplifier with a GPIO enable at most: nothing for firmware to talk to, so no model is
  needed beyond the enable pin.
- m5emu: modelled in [mod.rs](mod.rs) as its CTRL pin on the speaker path: high plays (as
  esp_codec_dev drives the PA pin unless the board inverts it), low shuts the speaker off.

## Known discrepancies

- The gain is taken as 0 dB and CTRL pulse modes, if the part has any, are not modelled; the
  datasheet copy was not machine-readable here.

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: 2 proofs reached it (2 with console checks, 2 with a golden picture) on 2 devices, of 228 on devices that carry it ([coverage](../../../../../docs/coverage.json)).
- E3: 1 unit test here; not reviewed whether their expected values come from the datasheet or from the model.
- E1: 1 entry under [Known discrepancies](#known-discrepancies).

## Datasheets

- [NS4150B.pdf](https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/products/atom/Atomic%20Echo%20Base/NS4150B.pdf) (m5stack.oss-cn-shenzhen.aliyuncs.com copy)
