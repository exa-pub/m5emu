# TAS2780

Texas Instruments smart amplifier, I2C + I2S/TDM. ESPHome default I2C address 0x38 ([ESPHome](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/tas2780/audio_dac.py#L48)); other strap addresses unverified.

Modelled in m5emu: [mod.rs](mod.rs).

## For the model

- Reg 0x00 selects the page (0, 1, 0xFD used); page 0: 0x01 software reset, 0x02 mode control (active / muted / shutdown) ([ESPHome tas2780.cpp](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/tas2780/tas2780.cpp#L13)).
- m5emu: modelled in [mod.rs](mod.rs): books and pages with every reset value of the datasheet (SLOSE75B), the software reset, the operating modes, amplifier level, TDM/I2S receive configuration (slot select, word length), digital volume, the address-offset slot and the SDZ pin; the address offset is given at construction (I2C 0x38-0x3F).

## Known discrepancies

- The gain counts AMP_LEVEL relative to its reset value (21 dBV as 0 dB) plus DVC.
- The port is I2S with FRAME_START 1 and RX_OFFSET 1, left-justified with both 0, TDM otherwise; the address-offset slot maps to the left (0) and right (1) slot.
- Limiter, brown-out protection, noise gate, sensing, diagnostics and interrupts are stored, not modelled (latched interrupts read 0); register access auto-increments within a page.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 1 firmware proof reached it (1 with console checks, 0 with a golden picture) on 1 device, of 1 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 2 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 3 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- [Datasheet (TI)](https://www.ti.com/lit/ds/symlink/tas2780.pdf)

## Reference drivers

- [ESPHome tas2780.cpp](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/tas2780/tas2780.cpp)
- [linux tas2780.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/sound/soc/codecs/tas2780.c)

## Devices using it (1 families, 1 variants)

[futureproofhomes/satellite1](../../../../../devices/futureproofhomes/src/satellite1)
