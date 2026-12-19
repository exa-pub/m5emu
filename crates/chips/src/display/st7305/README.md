# ST7305

Sitronix reflective LCD (RLCD) controller, SPI. Modelled in [mod.rs](mod.rs): 1-bit RAM in 4x2 blocks, CASET / RASET units, the 400x300 glass mounted a quarter turn.

## For the model

- The Waveshare RLCD 4.2 board drives a 400x300 panel ([config.h](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/waveshare/esp32-s3-rlcd-4.2/config.h#L36)) with a vendor init starting NVM load 0xD6 and booster 0xD1, then CASET/RASET ([init](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/waveshare/esp32-s3-rlcd-4.2/custom_lcd_display.cc#L197)); 1 bit per pixel, each byte a 4-wide by 2-tall block, bit `7 - (2*(x%4) + y%2)` ([LUT](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/waveshare/esp32-s3-rlcd-4.2/custom_lcd_display.cc#L127)). The code does not name the chip, so ST7305 is unverified there.
- m5emu: modelled.

## Known discrepancies

Guesses of the model:

- The chip is unverified on the one board that uses it.
- A set bit is white with INVON, black without.
- The RAM size (64 column units x 256 row units).
- Idle mode (38h / 39h) does not change the picture.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 3 firmware proofs reached it (2 with console checks, 3 with a golden picture) on 1 device, of 3 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 1 unit test in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any command and data stream without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 4 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [xiaozhi: esp32-s3-rlcd-4.2/custom_lcd_display.cc](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/waveshare/esp32-s3-rlcd-4.2/custom_lcd_display.cc)

## Devices using it (1 families, 1 variants)

[waveshare/esp32_s3_rlcd_4_2](../../../../../devices/waveshare/src/esp32_s3_rlcd_4_2)
