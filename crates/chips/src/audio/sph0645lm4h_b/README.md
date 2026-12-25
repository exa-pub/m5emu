# SPH0645LM4H-B

Knowles microphone, I2S.

Modelled in m5emu: [mod.rs](mod.rs).

## For the model

- I2S MEMS microphone: a model is an I2S RX source (24-bit samples left-justified in 32-bit slots,
  L/R pin selects the slot).
- m5emu: modelled by the generic I2S microphone in [i2s_mic](../i2s_mic/mod.rs): the L/R pin picks
  the slot, `slot_word` makes the data word from a host sample, the capture path follows the enable.
  Sensitivity and noise are the datasheet's (`Variant::microphone`), the level [audio/air.rs](../air.rs)'s.

## Known discrepancies

- The data word is taken as two's complement, MSB first, left-justified in the slot, 24 bits (18 on
  the SPH0645), with the other slot reading 0; the datasheets were not machine-readable here.

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: none: 1 proof on devices that carry it, and none reached it ([coverage](../../../../../docs/coverage.json)).
- E3: 1 unit test of the shared model ([i2s_mic](../i2s_mic)); none for this variant.
- E1: 1 entry under [Known discrepancies](#known-discrepancies).

## Datasheets

- No datasheet from the maker is linked.
