# LGS4056

Legend-Si PMIC / charger / gauge, no data bus.

## For the model

- Li-ion charger without a data bus (that it is linear: unverified): no model needed; firmware sees at most a charge-status pin or a battery ADC divider.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E0: not modelled; this directory documents the part for a future model.
- 5 proofs run on devices that carry it without a model ([catalog](../../../../../docs/catalog.md#chips)): they show only that firmware gets by without it.

## Datasheets

- No official datasheet from the maker linked yet.

## Devices using it (5 families, 5 variants)

[m5stack/chain_captain](../../../../../devices/m5stack/src/chain_captain), [m5stack/corep4x](../../../../../devices/m5stack/src/corep4x), [m5stack/sticks3](../../../../../devices/m5stack/src/sticks3), [m5stack/stopwatch](../../../../../devices/m5stack/src/stopwatch), [lilygo/t_display_p4](../../../../../devices/lilygo/src/t_display_p4)
