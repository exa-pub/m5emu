# IP5306

Injoinic power-bank SoC, I2C or none. The I2C variant answers at 0x75 ([M5Unified
IP5306_Class.hpp](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/power/IP5306_Class.hpp#L15)).

## For the model

- Registers used by M5Unified: 0x00-0x02 system control, 0x20-0x24 charger control, 0x70-0x72 and
  0x77-0x78 status ([M5Unified IP5306_Class.inl](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/power/IP5306_Class.inl#L17)). The I2C variant (M5Stack Core) exposes charge
  state and the power-key behaviour.
- Modelled in m5emu.

## Known discrepancies

- VOUT (`PowerChip::out`, `vout`) is 5 V while the chip is on and 0 V while it is off; the LED
  pins and the light-load shut-off of the output are not modelled.

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: 10 proofs reached it (3 with console checks, 9 with a golden picture) on 5 devices, of 15 on devices that carry it ([coverage](../../../../../docs/coverage.json)).
- E3: 3 unit tests here; not reviewed whether their expected values come from the datasheet or from the model.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 1 entry under [Known discrepancies](#known-discrepancies).
- E5 ([driver oracle](../../../../../tests/driver-oracle/README.md), nightly): M5Unified reads the
  level and the charger's state.

## Datasheets

- No datasheet from the maker is linked.

## Reference drivers

- [M5Unified IP5306_Class.inl](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/power/IP5306_Class.inl)
