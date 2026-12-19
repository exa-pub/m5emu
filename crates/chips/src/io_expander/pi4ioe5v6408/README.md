# PI4IOE5V6408

Diodes Inc. IO expander, I2C, I2C address 0x43 or 0x44.

Modelled in m5emu: [mod.rs](mod.rs).

## For the model

- 8-bit GPIO expander with its own register map.
- I2C address 0x43 (ADDR low) or 0x44 ([esp-bsp header](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/io_expander/esp_io_expander_pi4ioe5v6408/include/esp_io_expander_pi4ioe5v6408.h#L30-L31)).
- Registers: device ID / reset 0x01, direction 0x03 (1 = output, the opposite of TCA95xx), output 0x05, output high-Z 0x07, input default 0x09, pull enable 0x0B, pull select 0x0D (1 = up), input 0x0F, interrupt mask 0x11, interrupt status 0x13 ([esp_io_expander_pi4ioe5v6408.c](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/io_expander/esp_io_expander_pi4ioe5v6408/esp_io_expander_pi4ioe5v6408.c#L23-L32), [L93-L95](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/io_expander/esp_io_expander_pi4ioe5v6408/esp_io_expander_pi4ioe5v6408.c#L93-L95), [M5Unified](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/PI4IOE5V6408_Class.inl#L26-L50)).
- M5Unified only checks that register 0x01 reads non-zero ([PI4IOE5V6408_Class.inl](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/PI4IOE5V6408_Class.inl#L22)); its exact value is (unverified).

## Known discrepancies

- Register 0x01 reads 0xA2 after power-on, bit 1 (reset interrupt) clearing when read (guess).
- Power-on values: direction 0x00 (inputs), output 0x00, high-Z 0xFF, pull enable 0xFF, pull select 0x00, interrupt mask 0x00 with 0 = enabled (guess; esp-bsp's reset writes the same except direction 0xFF).
- An interrupt-status bit is set when an enabled input changes level and the status clears when 0x13 is read; the input default state is stored but not used (guess).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 15 firmware proofs reached it (12 with console checks, 12 with a golden picture) on 9 devices, of 20 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 2 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 3 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- [Datasheet (Diodes)](https://www.diodes.com/assets/Datasheets/PI4IOE5V6408.pdf)

## Reference drivers

- [esp-bsp: esp_io_expander_pi4ioe5v6408](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/io_expander/esp_io_expander_pi4ioe5v6408/esp_io_expander_pi4ioe5v6408.c)
- [M5Unified: PI4IOE5V6408_Class.inl](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/PI4IOE5V6408_Class.inl)

## Devices using it (5 families, 5 variants)

[m5stack/atoms3r_cam_m12_echo_base](../../../../../devices/m5stack/src/atoms3r_cam_m12_echo_base), [m5stack/atoms3r_echo_base](../../../../../devices/m5stack/src/atoms3r_echo_base), [m5stack/tab5](../../../../../devices/m5stack/src/tab5), [m5stack/atommatrix_echo_base](../../../../../devices/m5stack/src/atommatrix_echo_base), [m5stack/atoms3_echo_base](../../../../../devices/m5stack/src/atoms3_echo_base)
