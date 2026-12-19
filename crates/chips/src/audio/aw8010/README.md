# AW8010

Awinic amplifier, analog (GPIO enable).

## For the model

- Analog amplifier with a GPIO enable at most: nothing for firmware to talk to, so no model is needed beyond the enable pin.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E0: not modelled; this directory documents the part for a future model.
- 1 proof runs on devices that carry it without a model ([catalog](../../../../../docs/catalog.md#chips)): they show only that firmware gets by without it.

## Datasheets

- No official datasheet from the maker linked yet.

## Devices using it (1 families, 1 variants)

[movecall/cuican](../../../../../devices/movecall/src/cuican)
