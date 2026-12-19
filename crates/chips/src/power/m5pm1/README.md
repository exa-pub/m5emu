# M5PM1

M5Stack power-management MCU, I2C, I2C address 0x6E at 100 kHz ([M5Unified M5PM1_Class.hpp](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/power/M5PM1_Class.hpp#L15)).

Modelled in m5emu: [mod.rs](mod.rs) (stub: registers, power configuration, the five GPIOs, battery and input voltages).

## For the model

- Power key, rails, wake sources and a few GPIOs. That the firmware runs on a Puya PY32L020: unverified.
- M5Unified reads 4 bytes from reg 0x00 (device ID) to detect it, then reads the wake source at 0x05 and clears 0x09 (I2C idle sleep) and 0x0A (watchdog) ([M5Unified M5PM1_Class.inl](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/power/M5PM1_Class.inl#L69)); register list at the top of that file.
- It can stop answering briefly (M5Unified retries the probe).

## Known discrepancies

- Reset values (DCDC and LDO on, GPIOs inputs, USB source, VBAT 4.1 V, VIN 5.0 V) are guesses; the power key, sleep, watchdog, PWM and interrupts are registers only.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 11 firmware proofs reached it (5 with console checks, 10 with a golden picture) on 4 devices, of 11 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 1 unit test in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 1 entry under [Known discrepancies](#known-discrepancies).
- The model is a stub: it answers enough for firmware to go on, nothing more.

## Datasheets

- [M5PM1_Datasheet_EN.pdf](https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1207/M5PM1_Datasheet_EN.pdf) (official, from the research)

## Reference drivers

- [M5Unified M5PM1_Class.inl](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/power/M5PM1_Class.inl)

## Devices using it (4 families, 4 variants)

[m5stack/chain_captain](../../../../../devices/m5stack/src/chain_captain), [m5stack/corep4x](../../../../../devices/m5stack/src/corep4x), [m5stack/sticks3](../../../../../devices/m5stack/src/sticks3), [m5stack/stopwatch](../../../../../devices/m5stack/src/stopwatch)
