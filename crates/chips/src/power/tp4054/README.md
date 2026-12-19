# TP4054

maker unknown PMIC / charger / gauge, no data bus.

## For the model

- Li-ion charger without a data bus (that it is linear: unverified): no model needed; firmware sees at most a charge-status pin or a battery ADC divider.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E0: not modelled; this directory documents the part for a future model.
- 2 proofs run on devices that carry it without a model ([catalog](../../../../../docs/catalog.md#chips)): they show only that firmware gets by without it.

## Datasheets

- No official datasheet from the maker linked yet.

## Devices using it (6 families, 6 variants)

[kevin/sp_dev](../../../../../devices/kevin/src/sp_dev), [lcdwiki/es3c28p](../../../../../devices/lcdwiki/src/es3c28p), [lcdwiki/es3c35p](../../../../../devices/lcdwiki/src/es3c35p), [lcdwiki/es3c40p](../../../../../devices/lcdwiki/src/es3c40p), [magiclick/magiclick_2p4](../../../../../devices/magiclick/src/magiclick_2p4), [magiclick/magiclick_2p5](../../../../../devices/magiclick/src/magiclick_2p5)
