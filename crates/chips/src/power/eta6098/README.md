# ETA6098

ETA Solutions PMIC / charger / gauge, no data bus.

Modelled in m5emu: [mod.rs](mod.rs) (the cell, a constant-current charge and the status output).

## For the model

- Li-ion charger without a data bus (that it is linear: unverified): firmware sees at most a
  charge-status pin or a battery ADC divider.

## Known discrepancies

- No ETA6098 datasheet: STAT is modelled as on the ETA6096/ETA6986 ([ETA6096](https://wmsc.lcsc.com/wmsc/upload/file/pdf/v2/lcsc/2307171444_etasolution-ETA6096D3K_C7465538.pdf), [ETA6986](https://wmsc.lcsc.com/wmsc/upload/file/pdf/v2/lcsc/2307171444_etasolution-ETA6986F3W_C7465539.pdf)): open
  drain, low while charging (guess).
- The charge current is a board parameter (default 500 mA) tapering over the last tenth to 4.2 V
  (guess).

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: none: 67 proofs on devices that carry it, and none reached it ([coverage](../../../../../docs/coverage.json)).
- E3: 2 unit tests here; not reviewed whether their expected values come from the datasheet or from the model.
- E1: 2 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- No datasheet from the maker is linked.
