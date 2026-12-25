# I2S mic (part not named)

maker unknown microphone, I2S.

Modelled in m5emu: [mod.rs](mod.rs).

## For the model

- I2S MEMS microphone: a model is an I2S RX source (24-bit samples left-justified in 32-bit slots,
  L/R pin selects the slot; per the datasheets, unverified against code). Boards here name no part.
- m5emu: modelled by the generic I2S microphone in [i2s_mic](../i2s_mic/mod.rs): the L/R pin picks
  the slot, `slot_word` makes the data word from a host sample, the capture path follows the enable.
  Sensitivity and noise are the MSM261S4030H0R's (a guess), the level [audio/air.rs](../air.rs)'s.

## Known discrepancies

- The data word is taken as two's complement, MSB first, left-justified in the slot, 24 bits (18 on
  the SPH0645), with the other slot reading 0; the datasheets were not machine-readable here.

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: 16 proofs reached it (15 with console checks, 14 with a golden picture) on 13 devices, of 21 on devices that carry it ([coverage](../../../../../docs/coverage.json)).
- E3: 1 unit test here; not reviewed whether their expected values come from the datasheet or from the model.
- E1: 1 entry under [Known discrepancies](#known-discrepancies).

## Datasheets

- No datasheet from the maker is linked.
