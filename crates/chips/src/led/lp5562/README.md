# LP5562

Texas Instruments four-channel LED driver with program engines, I2C, address 0x30-0x33.

Modelled in m5emu: [mod.rs](mod.rs) (register file, reset, the I2C-controlled PWM of each channel).

## For the model

- ENABLE 0x00 (bit 6 master enable), PWM B/G/R/W 0x02/0x03/0x04/0x0E, CONFIG 0x08, RESET 0x0D (0xFF), ENG_SEL 0x70 ([linux leds-lp5562.c](https://github.com/torvalds/linux/blob/master/drivers/leds/leds-lp5562.c)).
- The AtomS3R drives its LCD backlight from W (xiaozhi `m5stack/atoms3r-echo-base`).

## Known discrepancies

- The engines are not modelled: a channel mapped to an engine is off. The PWM is taken as linear (the logarithmic curve of ENABLE bit 7 is not applied) and the current registers do not scale the brightness (guesses).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 8 firmware proofs reached it (3 with console checks, 8 with a golden picture) on 3 devices, of 8 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 1 unit test in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 1 entry under [Known discrepancies](#known-discrepancies).

## Datasheets

- [LP5562 datasheet (TI)](https://www.ti.com/lit/ds/symlink/lp5562.pdf)
