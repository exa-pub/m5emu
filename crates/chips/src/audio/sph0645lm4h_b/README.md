# SPH0645LM4H-B

Knowles microphone, I2S.

Modelled in m5emu: [mod.rs](mod.rs).

## For the model

- I2S MEMS microphone: a model is an I2S RX source (24-bit samples left-justified in 32-bit slots, L/R pin selects the slot).
- m5emu: modelled by the generic I2S microphone in [i2s_mic](../i2s_mic/mod.rs): the L/R pin picks the slot, `slot_word` makes the data word from a host sample, the capture path follows the enable.

## Known discrepancies

- The data word is taken as two's complement, MSB first, left-justified in the slot, 24 bits (18 on the SPH0645), with the other slot reading 0; the datasheets were not machine-readable here. Sensitivity is not modelled (a full-scale host sample is a full-scale word).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: none: 1 proof on devices that carry it, and none reached it ([coverage](../../../../../docs/coverage.json)).
- E3: 1 unit test of the shared model ([i2s_mic](../i2s_mic)); none for this variant.
- E1: 1 entry under [Known discrepancies](#known-discrepancies).

## Datasheets

- No official datasheet from the maker linked yet.

## Devices using it (1 families, 1 variants)

[onju/onju_voice](../../../../../devices/onju/src/onju_voice)
