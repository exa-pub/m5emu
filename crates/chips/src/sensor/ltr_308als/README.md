# LTR-308ALS

Lite-On environment / light sensor, I2C, I2C address 0x53.

## For the model

- Ambient light. m5emu: not modelled.
- I2C address 0x53; CTRL 0x00 (0x02 enables ALS), GAIN 0x05, PART_ID 0x06 reads 0xB1, data from 0x0D
  ([Mixly ltr308al.py](https://github.com/mixly/Mixly_Arduino/blob/af671a5c115076833956c56b04acbfd58424205c/boards/default/micropython/build/lib/ltr308al.py#L14-L27), [ID check](https://github.com/mixly/Mixly_Arduino/blob/af671a5c115076833956c56b04acbfd58424205c/boards/default/micropython/build/lib/ltr308al.py#L51)).

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E0: not modelled; this directory documents the part for a future model.
- 1 proof runs on devices that carry it without a model ([catalog](../../../../../docs/catalog.md#chips)): they show only that firmware gets by without it.

## Datasheets

- No datasheet from the maker is linked.

## Reference drivers

- [Mixly: ltr308al.py](https://github.com/mixly/Mixly_Arduino/blob/af671a5c115076833956c56b04acbfd58424205c/boards/default/micropython/build/lib/ltr308al.py)
