# I2S mic (part not named)

maker unknown microphone, I2S.

Modelled in m5emu: [mod.rs](mod.rs).

## For the model

- I2S MEMS microphone: a model is an I2S RX source (24-bit samples left-justified in 32-bit slots, L/R pin selects the slot; per the datasheets, unverified against code). Boards here name no part.
- m5emu: modelled by the generic I2S microphone in [i2s_mic](../i2s_mic/mod.rs): the L/R pin picks the slot, `slot_word` makes the data word from a host sample, the capture path follows the enable.

## Known discrepancies

- The data word is taken as two's complement, MSB first, left-justified in the slot, 24 bits (18 on the SPH0645), with the other slot reading 0; the datasheets were not machine-readable here. Sensitivity is not modelled (a full-scale host sample is a full-scale word).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 16 firmware proofs reached it (12 with console checks, 14 with a golden picture) on 13 devices, of 21 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 1 unit test in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E1: 1 entry under [Known discrepancies](#known-discrepancies).

## Datasheets

- No official datasheet from the maker linked yet.

## Devices using it (19 families, 20 variants)

[diy/bread_compact_esp32_s3](../../../../../devices/diy/src/bread_compact_esp32_s3), [freenove/media_kit_1_14](../../../../../devices/freenove/src/media_kit_1_14), [guition/taiji_pi_s3](../../../../../devices/guition/src/taiji_pi_s3), [wk/esp32_s3_dev](../../../../../devices/wk/src/esp32_s3_dev), [zhengchen/tft_1_54](../../../../../devices/zhengchen/src/tft_1_54), [diy/bread_compact_esp32](../../../../../devices/diy/src/bread_compact_esp32), [diy/electronbot](../../../../../devices/diy/src/electronbot), [diy/otto_robot](../../../../../devices/diy/src/otto_robot), [du/chatx](../../../../../devices/du/src/chatx), [freenove/media_kit_3_5](../../../../../devices/freenove/src/media_kit_3_5), [generic/hu_087](../../../../../devices/generic/src/hu_087), [generic/minispeaker_0_96](../../../../../devices/generic/src/minispeaker_0_96), [kevin/sp_dev](../../../../../devices/kevin/src/sp_dev), [qebabe/xiaoche](../../../../../devices/qebabe/src/xiaoche), [raspiaudio/mangacast](../../../../../devices/raspiaudio/src/mangacast), [raspiaudio/muse_proto](../../../../../devices/raspiaudio/src/muse_proto), [wdmomo/esp32_cgc](../../../../../devices/wdmomo/src/esp32_cgc), [xiaozhi_vietnam/dtd](../../../../../devices/xiaozhi_vietnam/src/dtd), [xiaozhi_vietnam/nvt](../../../../../devices/xiaozhi_vietnam/src/nvt)
