# GXHTC3

maker unknown environment / light sensor, I2C, I2C address 0x70.

Modelled in m5emu by the [SHTC3 model](../shtc3/mod.rs) ([mod.rs](mod.rs) selects the variant).

## For the model

- SHTC3-compatible temperature/humidity sensor (see [SHTC3](../../sensor/shtc3/README.md)).
- I2C address 0x70; the same commands as SHTC3: read ID 0xEFC8, wake-up 0x3517, measure 0x7CA2, sleep 0xB098; 6-byte result with CRC-8 (poly 0x31, init 0xFF) ([gxhtc3.c, ESP-IDF demo](https://github.com/XuSenfeng/device_platform/blob/e14af984ece52959658a21c86bf6b645fb0719a9/src/bsp/gxhtc3.c#L18-L114)).
- Its ID value is (unverified); whether the Linux shtc1 driver's SHTC3 ID mask accepts it is (unverified).

## Known discrepancies

- Answers exactly like the SHTC3, including the ID 0x0887 (guess).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: none: no proof runs on a device that carries it ([coverage](../../../../../docs/coverage.json)).
- E3: 3 unit tests of the shared model ([shtc3](../shtc3)); none for this variant.
- E3 (robustness): `tests/fuzz.rs` sends the shared model ([shtc3](../shtc3)) any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 1 entry under [Known discrepancies](#known-discrepancies).

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [XuSenfeng/device_platform: gxhtc3.c](https://github.com/XuSenfeng/device_platform/blob/e14af984ece52959658a21c86bf6b645fb0719a9/src/bsp/gxhtc3.c)
- [linux: hwmon/shtc1.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/hwmon/shtc1.c)

## Devices using it (1 families, 1 variants)

[lckfb/szpi_esp32_c3](../../../../../devices/lckfb/src/szpi_esp32_c3)
