# PDM mic (part not named)

maker unknown microphone, PDM.

Modelled in m5emu: [mod.rs](mod.rs).

## For the model

- PDM microphone: clock in, 1-bit data out; the ESP32 I2S peripheral decimates it in PDM RX mode
  (m5emu does this for the SPM1423). Boards here name no part.
- m5emu: modelled by the generic PDM microphone in [pdm_mic](../pdm_mic/mod.rs): a capture path in
  the channel SELECT picks, on while enabled; the SoC's I2S model does the decimation.
  Sensitivity and noise are the MSM261S4030H0R's (a guess), the level [audio/air.rs](../air.rs)'s.

## Known discrepancies

- Which clock edge carries which channel is not modelled.

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: 5 proofs reached it (5 with console checks, 1 with a golden picture) on 4 devices, of 7 on devices that carry it ([coverage](../../../../../docs/coverage.json)).
- E3: 1 unit test here; not reviewed whether their expected values come from the datasheet or from the model.
- E1: 1 entry under [Known discrepancies](#known-discrepancies).

## Datasheets

- No datasheet from the maker is linked.
