# MP2636

MPS PMIC / charger / gauge, no data bus.

## For the model

- Li-ion charger without a data bus (that it is linear: unverified): no model needed; firmware sees at most a charge-status pin or a battery ADC divider.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E0: not modelled; this directory documents the part for a future model.

## Datasheets

- No official datasheet from the maker linked yet.

## Devices using it (2 families, 2 variants)

[spotpear/ball](../../../../../devices/spotpear/src/ball), [spotpear/tv](../../../../../devices/spotpear/src/tv)
