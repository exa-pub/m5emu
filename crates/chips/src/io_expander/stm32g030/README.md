# STM32G030 (co-processor)

STMicroelectronics IO expander, I2C, I2C address 0x1A.

## For the model

- STM32 MCU with board-specific firmware (Echo Pyramid touch and LEDs): model the firmware's I2C protocol, not the MCU. m5emu: modelled ([mod.rs](mod.rs)).
- I2C address 0x1A; speaker restart 0xA0, RGB brightness 0x10/0x11, LED colour arrays from 0x20 and 0x60, 4 bytes per LED (B, G, R, 0), up to 13 LEDs per strip ([xiaozhi atoms3r_echo_pyramid.cc](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/m5stack/atoms3r-echo-pyramid/atoms3r_echo_pyramid.cc#L30-L40), [L169-L193](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/m5stack/atoms3r-echo-pyramid/atoms3r_echo_pyramid.cc#L169-L193)). Touch registers are (unverified).
- That the MCU is an STM32G030 is (unverified).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 2 firmware proofs reached it (2 with console checks, 2 with a golden picture) on 1 device, of 3 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 2 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 1 guess marked in the code; none listed under Known discrepancies yet.

## Datasheets

- [Datasheet (ST)](https://www.st.com/resource/en/datasheet/stm32g030c6.pdf)

## Reference drivers

- [xiaozhi: m5stack/atoms3r-echo-pyramid](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/m5stack/atoms3r-echo-pyramid/atoms3r_echo_pyramid.cc)

## Devices using it (1 families, 1 variants)

[m5stack/atoms3r_echo_pyramid](../../../../../devices/m5stack/src/atoms3r_echo_pyramid)
