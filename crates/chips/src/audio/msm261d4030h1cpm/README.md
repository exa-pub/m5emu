# MSM261D4030H1CPM

MEMSensing microphone, PDM.

Modelled in m5emu: [mod.rs](mod.rs).

## For the model

- PDM microphone: clock in, 1-bit data out; the ESP32 I2S peripheral decimates it in PDM RX mode (m5emu does this for the SPM1423).
- m5emu: modelled by the generic PDM microphone in [pdm_mic](../pdm_mic/mod.rs): a capture path in the channel SELECT picks, on while enabled; the SoC's I2S model does the decimation.

## Known discrepancies

- Which clock edge carries which channel and the sensitivity are not modelled.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: none: 1 proof on devices that carry it, and none reached it ([coverage](../../../../../docs/coverage.json)).
- E3: 1 unit test of the shared model ([pdm_mic](../pdm_mic)); none for this variant.
- E1: 1 entry under [Known discrepancies](#known-discrepancies).

## Datasheets

- No official datasheet from the maker linked yet.

## Devices using it (1 families, 1 variants)

[guition/jc3636k718c](../../../../../devices/guition/src/jc3636k718c)
