# TP4057

maker unknown PMIC / charger / gauge, no data bus.

## For the model

- Li-ion charger without a data bus (that it is linear: unverified): no model needed; firmware sees at most a charge-status pin or a battery ADC divider.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E0: not modelled; this directory documents the part for a future model.
- 10 proofs run on devices that carry it without a model ([catalog](../../../../../docs/catalog.md#chips)): they show only that firmware gets by without it.

## Datasheets

- No official datasheet from the maker linked yet.

## Devices using it (5 families, 6 variants)

[espressif/esp_vocat](../../../../../devices/espressif/src/esp_vocat), [espressif/esp_mosaico](../../../../../devices/espressif/src/esp_mosaico), [espressif/esp_sensairshuttle](../../../../../devices/espressif/src/esp_sensairshuttle), [m5stack/cardputer](../../../../../devices/m5stack/src/cardputer), [rymcu/bigsmart](../../../../../devices/rymcu/src/bigsmart)
