# AW87559

Awinic class-K amplifier, I2C control + analog input. I2C address 0x5B on the Echo Pyramid ([xiaozhi atoms3r_echo_pyramid.cc](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/m5stack/atoms3r-echo-pyramid/atoms3r_echo_pyramid.cc#L31)).

## For the model

- Reg 0x00 reads ID 0x5A; 0x01 system control; 0x06 PA gain (low 5 bits) ([xiaozhi atoms3r_echo_pyramid.cc](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/m5stack/atoms3r-echo-pyramid/atoms3r_echo_pyramid.cc#L42)).
- m5emu: modelled ([mod.rs](mod.rs)).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 2 firmware proofs reached it (2 with console checks, 2 with a golden picture) on 1 device, of 3 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 1 unit test in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 1 guess marked in the code; none listed under Known discrepancies yet.

## Datasheets

- [DS_AW87559_EN_V1.4.pdf](https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1214/DS_AW87559_EN_V1.4.pdf) (m5stack-doc.oss-cn-shenzhen.aliyuncs.com copy, from the research)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [xiaozhi atoms3r_echo_pyramid.cc (Aw87559 class)](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/m5stack/atoms3r-echo-pyramid/atoms3r_echo_pyramid.cc#L135)

## Devices using it (1 families, 1 variants)

[m5stack/atoms3r_echo_pyramid](../../../../../devices/m5stack/src/atoms3r_echo_pyramid)
