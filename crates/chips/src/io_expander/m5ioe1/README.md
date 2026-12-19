# M5IOE1

M5Stack (firmware on Puya PY32L020) IO expander, I2C.

## For the model

- M5Stack IO-expander MCU, 14 GPIOs. m5emu: modelled as a register file with GPIO semantics ([mod.rs](mod.rs)). The PY32L020 part is (unverified).
- I2C address 0x4F by default ([M5Unified M5IOE1_Class.hpp](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/M5IOE1_Class.hpp#L15)); esp-bsp also lists 0x50 and 0x6F-0x76 ([esp-bsp header](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/io_expander/esp_io_expander_m5ioe1/include/esp_io_expander_m5ioe1.h#L53-L62)).
- 16-bit little-endian register pairs (low byte IO1-IO8): UID 0x00, revision 0x02, mode 0x03 (1 = output), output 0x05, input 0x07, pull-up 0x09, pull-down 0x0B, interrupt enable 0x0D, GPIO_IS 0x11, drive 0x13 (1 = open drain), PWM duty from 0x1B, I2C config 0x23, PWM frequency 0x25 ([esp-bsp .c](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/io_expander/esp_io_expander_m5ioe1/esp_io_expander_m5ioe1.c#L24-L34), [M5Unified .inl](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/M5IOE1_Class.inl#L13-L24)).
- It is firmware: esp-bsp waits 500 us after every transaction ([esp-bsp .c](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/io_expander/esp_io_expander_m5ioe1/esp_io_expander_m5ioe1.c#L18-L19)).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 10 firmware proofs reached it (8 with console checks, 9 with a golden picture) on 4 devices, of 10 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 3 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 1 guess marked in the code; none listed under Known discrepancies yet.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [esp-bsp: esp_io_expander_m5ioe1](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/io_expander/esp_io_expander_m5ioe1/esp_io_expander_m5ioe1.c)
- [M5Unified: M5IOE1_Class.inl](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/M5IOE1_Class.inl)

## Devices using it (3 families, 3 variants)

[m5stack/chain_captain](../../../../../devices/m5stack/src/chain_captain), [m5stack/corep4x](../../../../../devices/m5stack/src/corep4x), [m5stack/stopwatch](../../../../../devices/m5stack/src/stopwatch)
