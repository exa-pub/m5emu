# AHT30

Aosong environment / light sensor, I2C, I2C address 0x38.

Modelled in m5emu by the [AHT20 model](../aht20/mod.rs) ([mod.rs](mod.rs) selects the variant).

## For the model

- Temperature/humidity with the AHT20 command protocol (see [AHT20](../aht20/README.md)).
- I2C address 0x38 ([esp-bsp aht30.h](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/sensors/aht30/include/aht30.h#L15)).
- Trigger 0xAC 0x33 0x00, then 7 bytes ending in a CRC-8 (init 0xFF) ([aht30.c](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/sensors/aht30/aht30.c#L87), [L112-L117](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/sensors/aht30/aht30.c#L112-L117), [L161-L167](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/sensors/aht30/aht30.c#L161-L167)).

## Known discrepancies

- Behaves exactly like the AHT20 (guess).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: none: no proof runs on a device that carries it ([coverage](../../../../../docs/coverage.json)).
- E3: 2 unit tests of the shared model ([aht20](../aht20)); none for this variant.
- E3 (robustness): `tests/fuzz.rs` sends the shared model ([aht20](../aht20)) any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 1 entry under [Known discrepancies](#known-discrepancies).

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [esp-bsp: sensors/aht30](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/sensors/aht30/aht30.c)
- [linux: hwmon/aht10.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/hwmon/aht10.c)

## Devices using it (1 families, 3 variants)

[nologo/xingzhi_cube](../../../../../devices/nologo/src/xingzhi_cube) (option)
