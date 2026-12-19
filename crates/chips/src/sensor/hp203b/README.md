# HP203B

maker unknown environment / light sensor, I2C, I2C address 0x76 or 0x77.

## For the model

- Barometer / altimeter driven by command bytes. m5emu: not modelled.
- I2C address 0x76 in Mixly ([hp203x.py](https://github.com/mixly/Mixly_Arduino/blob/af671a5c115076833956c56b04acbfd58424205c/boards/default/micropython/build/lib/hp203x.py#L16)); 0x77 is (unverified).
- Commands: soft reset 0x06, convert 0x40 | OSR<<2, read pressure 0x30, altitude 0x31, temperature 0x32, recalibrate 0x28; ready flags in register 0x0D ([hp203x.py](https://github.com/mixly/Mixly_Arduino/blob/af671a5c115076833956c56b04acbfd58424205c/boards/default/micropython/build/lib/hp203x.py#L17-L31)).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E0: not modelled; this directory documents the part for a future model.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [Mixly: hp203x.py](https://github.com/mixly/Mixly_Arduino/blob/af671a5c115076833956c56b04acbfd58424205c/boards/default/micropython/build/lib/hp203x.py) (the MixGo vendor driver)

## Devices using it (1 families, 1 variants)

[mixgo/nova](../../../../../devices/mixgo/src/nova)
