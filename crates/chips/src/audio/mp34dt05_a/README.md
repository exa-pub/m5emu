# MP34DT05-A

STMicroelectronics microphone, PDM.

Modelled in m5emu: [mod.rs](mod.rs).

## For the model

- PDM microphone: clock in, 1-bit data out; the ESP32 I2S peripheral decimates it in PDM RX mode
  (m5emu does this for the SPM1423).
- m5emu: modelled by the generic PDM microphone in [pdm_mic](../pdm_mic/mod.rs): a capture path in
  the channel SELECT picks, on while enabled; the SoC's I2S model does the decimation.
  Sensitivity and noise are the datasheet's (`Variant::microphone`), the level [audio/air.rs](../air.rs)'s.

## Known discrepancies

- Which clock edge carries which channel is not modelled.

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: 4 proofs reached it (4 with console checks, 2 with a golden picture) on 3 devices, of 8 on devices that carry it ([coverage](../../../../../docs/coverage.json)).
- E3: 1 unit test of the shared model ([pdm_mic](../pdm_mic)); none for this variant.
- E1: 1 entry under [Known discrepancies](#known-discrepancies).

## Datasheets

- [Datasheet (ST)](https://www.st.com/resource/en/datasheet/mp34dt05-a.pdf)
