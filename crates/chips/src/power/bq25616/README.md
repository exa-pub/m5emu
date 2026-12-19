# BQ25616

Texas Instruments PMIC / charger / gauge, I2C.

## For the model

- Switch-mode charger with I2C. I2C address and register map: see the datasheet (not found in the drivers checked; Linux bq256xx does not list this part).
- m5emu: not modelled.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), baseline of the phase-1 audit (2026-12-19):

- E0: not modelled; this directory documents the part for a future model.

## Datasheets

- [Datasheet (TI)](https://www.ti.com/lit/ds/symlink/bq25616.pdf)

## Devices using it (1 families, 1 variants)

[seeed/reterminal_sticky](../../../../../devices/seeed/src/reterminal_sticky)
