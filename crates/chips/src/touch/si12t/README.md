# Si12T

Capacitive touch key IC (maker unknown), I2C (unverified).

## For the model

- No driver found in the libraries checked (SensorLib, M5GFX, xiaozhi); address and registers unverified.
- m5emu: not modelled.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E0: not modelled; this directory documents the part for a future model.
- 3 proofs run on devices that carry it without a model ([catalog](../../../../../docs/catalog.md#chips)): they show only that firmware gets by without it.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- None found yet.

## Devices using it (1 families, 1 variants)

[m5stack/stackchan](../../../../../devices/m5stack/src/stackchan)
