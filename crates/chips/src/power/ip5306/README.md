# IP5306

Injoinic power-bank SoC, I2C or none. The I2C variant answers at 0x75 ([M5Unified IP5306_Class.hpp](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/power/IP5306_Class.hpp#L15)).

## For the model

- Registers used by M5Unified: 0x00-0x02 system control, 0x20-0x24 charger control, 0x70-0x72 and 0x77-0x78 status ([M5Unified IP5306_Class.inl](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/power/IP5306_Class.inl#L17)). The I2C variant (M5Stack Core) exposes charge state and the power-key behaviour.
- Modelled in m5emu.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 10 firmware proofs reached it (1 with console checks, 9 with a golden picture) on 5 devices, of 15 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 2 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [M5Unified IP5306_Class.inl](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/power/IP5306_Class.inl)

## Devices using it (4 families, 4 variants)

[guition/jc1060p470](../../../../../devices/guition/src/jc1060p470), [guition/jc4827w543](../../../../../devices/guition/src/jc4827w543), [guition/jc4880p443](../../../../../devices/guition/src/jc4880p443), [raspiaudio/muse_luxe](../../../../../devices/raspiaudio/src/muse_luxe)
