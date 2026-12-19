# Si5351

Skyworks (Silicon Labs) Si5351A-B, an I2C clock generator at 0x60: two PLLs from a 25 MHz
crystal, multisynth dividers and up to three clock outputs. Stub in [mod.rs](mod.rs): it stores
what is written, answers a status of 00h and computes CLK1's frequency for the board; what is a
guess is at its top.

## For the model

- M5Stack's Echo Pyramid makes its codecs' MCLK with it on CLK1; the board code's `Si5351` class
  writes the registers the model reads ([xiaozhi-esp32 `atoms3r_echo_pyramid.cc`](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/m5stack/atoms3r-echo-pyramid/atoms3r_echo_pyramid.cc)).
- Register map: the datasheet below and Skyworks' AN619 (not pinned here yet).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 2 firmware proofs reached it (2 with console checks, 2 with a golden picture) on 1 device, of 3 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 1 unit test in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 1 guess marked in the code; none listed under Known discrepancies yet.
- The model is a stub: it answers enough for firmware to go on, nothing more.

## Datasheets

- [Si5351-B (M5Stack's copy)](https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1214/Si5351-B.pdf)

## Devices using it

[m5stack/atoms3r_echo_pyramid](../../../../../devices/m5stack/src/atoms3r_echo_pyramid)
