# SHT30

Sensirion temperature and humidity sensor (SHT3x-DIS), I2C, address 0x44 or 0x45.

Modelled in m5emu: [mod.rs](mod.rs) (SHT30/31/35).

## For the model

- Two-byte commands: single shot 2C06h/2C0Dh/2C10h (clock stretching) and 2400h/240Bh/2416h (polling), soft reset 30A2h, status F32Dh; a CRC-8 (poly 0x31, init 0xFF) after every word; T = -45 + 175 S / 65535, RH = 100 S / 65535 ([linux sht3x.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/hwmon/sht3x.c#L32-L66)).
- M5EPD's SHT3x library sends 2C06h and reads six bytes at once ([SHT3x.cpp](https://github.com/m5stack/M5EPD/blob/ef1be61debdd8a93873b081f54363945c00c4056/src/utility/SHT3x.cpp)).

## Known discrepancies

- With clock stretching the result is there at once: the time the chip holds SCL is not charged (guess).
- The status register reads 0; the heater does not warm what the sensor reports (guess).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 1 firmware proof reached it (1 with console checks, 1 with a golden picture) on 1 device, of 3 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 2 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 2 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- [Product page (Sensirion)](https://sensirion.com/products/catalog/SHT30-DIS-B)
