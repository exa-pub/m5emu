# RM67162

Raydium AMOLED display driver, 240 × 536, MIPI DCS over quad SPI (or SPI with D/C).

- m5emu: [mod.rs](mod.rs), a DCS panel spec on quad SPI with WRDISBV luminance.
- Reference driver: [T-Display-S3-AMOLED factory `rm67162.cpp`](https://github.com/Xinyuan-LilyGO/T-Display-S3-AMOLED/blob/master/examples/factory/rm67162.cpp),
  [LilyGo-AMOLED-Series `initSequence.cpp`](https://github.com/Xinyuan-LilyGO/LilyGo-AMOLED-Series/blob/master/src/initSequence.cpp)
- No datasheet from the maker is linked.

## Known discrepancies

Guesses of the model:

- WRDISBV resets to 00h.
- RDDID reads 00h.

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: 3 proofs reached it (3 with console checks, 3 with a golden picture) on 2 devices, of 3 on devices that carry it ([coverage](../../../../../docs/coverage.json)).
- E3: 1 unit test here; not reviewed whether their expected values come from the datasheet or from the model.
- E3 (robustness): `tests/fuzz.rs` sends it any command and data stream without a panic.
- E1: 2 entries under [Known discrepancies](#known-discrepancies).
