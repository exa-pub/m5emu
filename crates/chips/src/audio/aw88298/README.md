# AW88298

Awinic smart amplifier, I2C + I2S, I2C address 0x36 ([M5Unified.inl](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/M5Unified.inl#L591); esp_codec_dev writes 0x36 << 1).

## For the model

- 8-bit register addresses, 16-bit values sent MSB first (M5Unified byte-swaps before writing, [M5Unified.inl](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/M5Unified.inl#L594)).
- Reg 0x00 is the ID register, 0x1852 (documented in [esp_codec_dev aw88298_reg.h](https://github.com/espressif/esp-adf/blob/dc76461e6e24b021d3d33f51281ed0b5206f7a9b/components/esp_codec_dev/device/aw88298/aw88298_reg.h#L80); the driver does not check it).
- CoreS3 bring-up writes 0x61 (boost off), 0x04 = 0x4040 (I2S on, not powered down), 0x05 (mute off) ([M5Unified.inl](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/M5Unified.inl#L648)).
- m5emu: modelled in [mod.rs](mod.rs); what it does and what is a guess is at its top.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 7 firmware proofs reached it (4 with console checks, 7 with a golden picture) on 3 devices, of 12 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 1 unit test in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 1 guess marked in the code; none listed under Known discrepancies yet.

## Datasheets

- [AW88298.PDF](https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/datasheet/core/K128%20CoreS3/AW88298.PDF) (m5stack.oss-cn-shenzhen.aliyuncs.com copy, from the research)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [esp_codec_dev aw88298.c](https://github.com/espressif/esp-adf/blob/dc76461e6e24b021d3d33f51281ed0b5206f7a9b/components/esp_codec_dev/device/aw88298/aw88298.c)
- [M5Unified M5Unified.inl (CoreS3 speaker setup)](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/M5Unified.inl)

## Devices using it (2 families, 2 variants)

[m5stack/cores3](../../../../../devices/m5stack/src/cores3), [m5stack/stackchan](../../../../../devices/m5stack/src/stackchan)
