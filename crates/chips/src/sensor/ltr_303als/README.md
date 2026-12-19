# LTR-303ALS

Lite-On environment / light sensor, I2C, I2C address 0x29.

Modelled in m5emu by the [LTR-553 model](../ltr553/mod.rs) ([mod.rs](mod.rs) selects the variant).

## For the model

- Ambient light (two channels).
- I2C address 0x29 ([Adafruit_LTR329_LTR303.h](https://github.com/adafruit/Adafruit_LTR329_LTR303/blob/5c001574c5699a9e42775682e3a1766433ea2923/Adafruit_LTR329_LTR303.h#L26)).
- PART_ID 0x86 reads 0xA0 (Linux compares the high nibble, 0xA), MANUFAC_ID 0x87 reads 0x05 ([Adafruit .cpp](https://github.com/adafruit/Adafruit_LTR329_LTR303/blob/5c001574c5699a9e42775682e3a1766433ea2923/Adafruit_LTR329_LTR303.cpp#L60-L66), [linux ltr501.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/iio/light/ltr501.c#L1234-L1235), [L1544](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/iio/light/ltr501.c#L1544)).
- ALS_CONTR 0x80 (mode, SW reset), MEAS_RATE 0x85, data 0x88-0x8B (read all four), STATUS 0x8C, interrupt 0x8F ([Adafruit .h](https://github.com/adafruit/Adafruit_LTR329_LTR303/blob/5c001574c5699a9e42775682e3a1766433ea2923/Adafruit_LTR329_LTR303.h#L27-L38)).

## Known discrepancies

- Counts: CH0 = lux × gain × integration / 100 ms, CH1 = CH0 × the infrared share (guess).
- INT, thresholds and persistence are stored but not acted on.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 1 firmware proof reached it (1 with console checks, 0 with a golden picture) on 1 device, of 2 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 2 unit tests of the shared model ([ltr553](../ltr553)); none for this variant.
- E3 (robustness): `tests/fuzz.rs` sends the shared model ([ltr553](../ltr553)) any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 2 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [linux: light/ltr501.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/iio/light/ltr501.c)
- [Adafruit_LTR329_LTR303](https://github.com/adafruit/Adafruit_LTR329_LTR303/blob/5c001574c5699a9e42775682e3a1766433ea2923/Adafruit_LTR329_LTR303.cpp)

## Devices using it (2 families, 2 variants)

[dfrobot/unihiker_k10](../../../../../devices/dfrobot/src/unihiker_k10), [futureproofhomes/satellite1](../../../../../devices/futureproofhomes/src/satellite1)
