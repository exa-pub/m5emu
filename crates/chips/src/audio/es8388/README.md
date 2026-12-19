# ES8388

Everest Semiconductor stereo codec, I2C + I2S. I2C address 0x10, alternative 0x11 ([esp_codec_dev es8388_codec.h](https://github.com/espressif/esp-adf/blob/dc76461e6e24b021d3d33f51281ed0b5206f7a9b/components/esp_codec_dev/device/include/es8388_codec.h#L21), 8-bit 0x20/0x22; ESPHome default 0x10). That CE selects it: unverified.

Modelled in m5emu: [mod.rs](mod.rs).

## For the model

- Linux drives it with the ES8328 driver ([linux es8328-i2c.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/sound/soc/codecs/es8328-i2c.c#L27)), so the register maps match.
- No chip-ID register in the drivers checked.
- m5emu: modelled in [mod.rs](mod.rs): registers 0-52 with the datasheet's defaults (rev 5.0, m5stack copy) and SCPReset, and both paths decoded from them: power management, serial formats, mutes, digital volumes, microphone PGAs, DAC-to-mixer switches and the volume of the output pair the board uses (given at construction).

## Known discrepancies

- MicAmp codes above 8 are taken as +24 dB (the drivers write 0xBB; the table ends at +24 dB).
- SCPReset (reg 0 bit 7) leaves the register at its default; reads and writes auto-increment.
- ALC, noise gate, line-in bypass to the mixers, 3D and shelving filters, master-mode clock dividers and power-up timing are not modelled.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 16 firmware proofs reached it (14 with console checks, 15 with a golden picture) on 11 devices, of 16 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 4 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 3 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- [ES8388.pdf](https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1141/ES8388.pdf) (m5stack-doc.oss-cn-shenzhen.aliyuncs.com copy, from the research)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [esp_codec_dev es8388.c](https://github.com/espressif/esp-adf/blob/dc76461e6e24b021d3d33f51281ed0b5206f7a9b/components/esp_codec_dev/device/es8388/es8388.c)
- [linux es8328.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/sound/soc/codecs/es8328.c)
- [ESPHome es8388.cpp](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/es8388/es8388.cpp)

## Devices using it (8 families, 8 variants)

[m5stack/tab5](../../../../../devices/m5stack/src/tab5), [alientek/atk_dnesp32s3](../../../../../devices/alientek/src/atk_dnesp32s3), [alientek/atk_dnesp32s3m](../../../../../devices/alientek/src/atk_dnesp32s3m), [labplus/ledong_v2](../../../../../devices/labplus/src/ledong_v2), [labplus/mpython_v3](../../../../../devices/labplus/src/mpython_v3), [raspiaudio/muse_radio](../../../../../devices/raspiaudio/src/muse_radio), [yunliao/yunliao_s3](../../../../../devices/yunliao/src/yunliao_s3), [raspiaudio/muse_luxe](../../../../../devices/raspiaudio/src/muse_luxe)
