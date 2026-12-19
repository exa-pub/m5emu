# SC8002B

maker unknown amplifier, analog (GPIO enable).

## For the model

- Analog amplifier with a GPIO enable at most: nothing for firmware to talk to, so no model is needed beyond the enable pin.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E0: not modelled; this directory documents the part for a future model.
- 4 proofs run on devices that carry it without a model ([catalog](../../../../../docs/catalog.md#chips)): they show only that firmware gets by without it.

## Datasheets

- No official datasheet from the maker linked yet.

## Devices using it (3 families, 3 variants)

[lcdwiki/es3c28p](../../../../../devices/lcdwiki/src/es3c28p), [lcdwiki/es3c35p](../../../../../devices/lcdwiki/src/es3c35p), [lcdwiki/es3c40p](../../../../../devices/lcdwiki/src/es3c40p)
