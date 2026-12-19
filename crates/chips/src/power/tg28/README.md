# TG28

maker unknown PMIC / charger / gauge, I2C.

## For the model

- Name unverified: the xiaozhi board code for this device drives its PMIC at 0x34 with the AXP2101 class ([xiaozhi waveshare-s3-epaper-3.97.cc](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/waveshare/esp32-s3-epaper-3.97/waveshare-s3-epaper-3.97.cc#L22)), so it is likely AXP2101-compatible.
- m5emu: not modelled.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E0: not modelled; this directory documents the part for a future model.
- 3 proofs run on devices that carry it without a model ([catalog](../../../../../docs/catalog.md#chips)): they show only that firmware gets by without it.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [xiaozhi-esp32 waveshare-s3-epaper-3.97.cc](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/waveshare/esp32-s3-epaper-3.97/waveshare-s3-epaper-3.97.cc)

## Devices using it (1 families, 1 variants)

[waveshare/esp32_s3_epaper_3_97](../../../../../devices/waveshare/src/esp32_s3_epaper_3_97)
