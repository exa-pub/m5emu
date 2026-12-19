# RX8025T

Epson RTC, I2C, I2C address 0x32 ([ESPHome](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/rx8025t/time.py#L18)).

## For the model

- BCD time from 0x00; flag reg 0x0E with VDET (bit 0) and VLF (bit 1) ([ESPHome rx8025t.cpp](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/rx8025t/rx8025t.cpp#L9)). Not the same map as the older RX-8025 SA/NB (unverified).
- m5emu: not modelled.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E0: not modelled; this directory documents the part for a future model.
- 3 proofs run on devices that carry it without a model ([catalog](../../../../../docs/catalog.md#chips)): they show only that firmware gets by without it.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [ESPHome rx8025t.cpp](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/rx8025t/rx8025t.cpp)

## Devices using it (1 families, 1 variants)

[guition/jc1060p470](../../../../../devices/guition/src/jc1060p470)
