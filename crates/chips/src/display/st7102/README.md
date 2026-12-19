# ST7102

Sitronix display controller, MIPI-DSI.

## For the model

- Init sequence and DSI setup for the CoreP4X in xiaozhi board code ([m5stack_corep4x.cc](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/m5stack/corep4x/m5stack_corep4x.cc#L26)); the `esp_lcd_st7102` component it includes was not checked.
- m5emu: modelled in [mod.rs](mod.rs) as a DCS panel on MIPI-DSI; its RDDID answer is a guess.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 2 firmware proofs reached it (2 with console checks, 1 with a golden picture) on 1 device, of 2 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: no unit tests.
- E3 (robustness): `tests/fuzz.rs` sends it any command and data stream without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 2 guesses marked in the code; none listed under Known discrepancies yet.

## Datasheets

- [ST7102.pdf](https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1302/ST7102.pdf) (m5stack-doc.oss-cn-shenzhen.aliyuncs.com copy, from the research)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [xiaozhi: m5stack_corep4x.cc](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/m5stack/corep4x/m5stack_corep4x.cc)

## Devices using it (1 families, 1 variants)

[m5stack/corep4x](../../../../../devices/m5stack/src/corep4x)
