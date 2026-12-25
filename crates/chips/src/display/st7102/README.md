# ST7102

Sitronix display controller, MIPI-DSI.

## For the model

- Init sequence and DSI setup for the CoreP4X in xiaozhi board code ([m5stack_corep4x.cc](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/m5stack/corep4x/m5stack_corep4x.cc#L26)); the
  `esp_lcd_st7102` component it includes was not checked.
- m5emu: modelled in [mod.rs](mod.rs) as a DCS panel on MIPI-DSI; its RDDID answer is a guess.

## Known discrepancies

- 36h = 03h is taken to turn the picture by half, as on the ST7123 (**guess**): xiaozhi and M5GFX
  both send it on the CoreP4X and turn their picture back. A glass mounted upside down whose
  controller ignores 03h would look the same.
- The RDDID answer is a guess.

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: 3 proofs reached it (3 with console checks, 2 with a golden picture) on 1 device, of 3 on devices that carry it ([coverage](../../../../../docs/coverage.json)).
- E3: no unit tests.
- E3 (robustness): `tests/fuzz.rs` sends it any command and data stream without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 2 guesses marked in the code; none listed under Known discrepancies yet.

## Datasheets

- [ST7102.pdf](https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1302/ST7102.pdf) (m5stack-doc.oss-cn-shenzhen.aliyuncs.com copy)

## Reference drivers

- [xiaozhi: m5stack_corep4x.cc](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/m5stack/corep4x/m5stack_corep4x.cc)
