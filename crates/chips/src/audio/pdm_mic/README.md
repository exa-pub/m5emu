# PDM mic (part not named)

maker unknown microphone, PDM.

Modelled in m5emu: [mod.rs](mod.rs).

## For the model

- PDM microphone: clock in, 1-bit data out; the ESP32 I2S peripheral decimates it in PDM RX mode (m5emu does this for the SPM1423). Boards here name no part.
- m5emu: modelled by the generic PDM microphone in [pdm_mic](../pdm_mic/mod.rs): a capture path in the channel SELECT picks, on while enabled; the SoC's I2S model does the decimation.

## Known discrepancies

- Which clock edge carries which channel and the sensitivity are not modelled.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), baseline of the phase-1 audit (2026-12-19):

- E4: 4 firmware proofs (4 with console checks, 0 with a golden picture) on 3 devices that carry it ([catalog](../../../../../docs/catalog.md#chips)). Not instrumented: a proof may never address the chip, and goldens were recorded from the emulator.
- E3: 1 unit test in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E1: 1 entry under [Known discrepancies](#known-discrepancies).

## Datasheets

- No official datasheet from the maker linked yet.

## Devices using it (5 families, 6 variants)

[seeed/respeaker_lite](../../../../../devices/seeed/src/respeaker_lite), [seeed/respeaker_xvf3800](../../../../../devices/seeed/src/respeaker_xvf3800), [dfrobot/esp32_s3_ai_camera](../../../../../devices/dfrobot/src/esp32_s3_ai_camera), [doit/s3_aibox](../../../../../devices/doit/src/s3_aibox), [seeed/reterminal_sticky](../../../../../devices/seeed/src/reterminal_sticky)
