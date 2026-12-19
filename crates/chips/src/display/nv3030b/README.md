# NV3030B

Novatek display controller, SPI.

## For the model

- Only driver found is board code in xiaozhi ([esp_lcd_nv3030b.c](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/wk-esp32s3-dev/esp_lcd_nv3030b.c)); resolution not confirmed (unverified).
- m5emu: `dcs::Panel` with a 240 × 320 RAM (`mod.rs`); the vendor registers are accepted and ignored.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 2 firmware proofs reached it (2 with console checks, 2 with a golden picture) on 2 devices, of 2 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 1 unit test in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any command and data stream without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [xiaozhi: wk-esp32s3-dev/esp_lcd_nv3030b.c](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/wk-esp32s3-dev/esp_lcd_nv3030b.c)

## Devices using it (3 families, 3 variants)

[assistant_core/box_1_83_2mic](../../../../../devices/assistant_core/src/box_1_83_2mic), [assistant_core/box_2_0_touch](../../../../../devices/assistant_core/src/box_2_0_touch), [wk/esp32_s3_dev](../../../../../devices/wk/src/esp32_s3_dev) (option)
