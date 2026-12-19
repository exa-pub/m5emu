# AP5056

maker unknown PMIC / charger / gauge, no data bus.

## For the model

- Li-ion charger without a data bus (that it is linear: unverified): no model needed; firmware sees at most a charge-status pin or a battery ADC divider.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E0: not modelled; this directory documents the part for a future model.
- 4 proofs run on devices that carry it without a model ([catalog](../../../../../docs/catalog.md#chips)): they show only that firmware gets by without it.

## Datasheets

- No official datasheet from the maker linked yet.

## Devices using it (3 families, 3 variants)

[espressif/esp32_korvo](../../../../../devices/espressif/src/esp32_korvo), [espressif/esp32_s3_korvo_1](../../../../../devices/espressif/src/esp32_s3_korvo_1), [espressif/esp32_s3_korvo_2](../../../../../devices/espressif/src/esp32_s3_korvo_2)
