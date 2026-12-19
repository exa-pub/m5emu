# FUSB302B

onsemi USB-C PD controller, I2C. Default address 0x22 ([ESPHome](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/fusb302b/__init__.py#L46)); other part variants use 0x23-0x25.

## For the model

- Reg 0x01 is DEVICE_ID: version in bits 7:4 (0x80 = A, 0x90 = B), product variant (the I2C address) in bits 3:2, revision in bits 1:0 ([ESPHome fusb302b_registers.h](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/fusb302b/fusb302b_registers.h#L25)).
- m5emu: not modelled.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E0: not modelled; this directory documents the part for a future model.

## Datasheets

- [Datasheet (onsemi)](https://www.onsemi.com/pdf/datasheet/fusb302b-d.pdf)

## Reference drivers

- [linux fusb302.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/usb/typec/tcpm/fusb302.c)
- [ESPHome fusb302b.cpp](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/fusb302b/fusb302b.cpp)

## Devices using it (1 families, 1 variants)

[futureproofhomes/satellite1](../../../../../devices/futureproofhomes/src/satellite1)
