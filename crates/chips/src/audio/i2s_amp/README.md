# I2S amp (part not named)

maker unknown amplifier, I2S.

Modelled in m5emu: [mod.rs](mod.rs).

## For the model

- I2S input class-D amplifier with no control bus: a model is an I2S TX sink (m5emu plays the Core2
  NS4168 this way). Boards here name no part.
- m5emu: modelled by the generic I2S amplifier in [i2s_amp](../i2s_amp/mod.rs): the enable pin
  switches the playback path, the strapped slot is its route.

## Known discrepancies

- The voltage thresholds by which the enable pin selects the slot are not modelled: the board names
  the slot when it puts the part on.
- The gain is taken as 0 dB (a full-scale sample is a full-scale output) and any word length is
  accepted.

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: 25 proofs reached it (18 with console checks, 20 with a golden picture) on 21 devices, of 26 on devices that carry it ([coverage](../../../../../docs/coverage.json)).
- E3: 1 unit test here; not reviewed whether their expected values come from the datasheet or from the model.
- E1: 2 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- No datasheet from the maker is linked.
