# AW9523B

Awinic IO expander, I2C, I2C address 0x58-0x5B.

## For the model

- 16-bit GPIO expander with LED current drive. Modelled in m5emu (CoreS3, behind the `IoExpander` trait).
- I2C address 0x58-0x5B by AD0/AD1 ([esp-bsp header](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/io_expander/esp_io_expander_aw9523/include/esp_io_expander_aw9523.h#L53-L56)); CoreS3 uses 0x58 ([M5Unified](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/m5unified_i2c_addr.hpp#L15)).
- Input 0x00/0x01, output 0x02/0x03, config 0x04/0x05 (1 = input), interrupt disable 0x06/0x07, ID 0x10 reads 0x23, GCR 0x11 (bit 4 = P0 push-pull), LED/GPIO mode 0x12/0x13, soft reset 0x7F ([linux pinctrl-aw9523.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/pinctrl/pinctrl-aw9523.c#L42-L54), [direction](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/pinctrl/pinctrl-aw9523.c#L376)).
- esp-bsp init: write 0x00 to 0x7F, 0x10 to GCR, then direction and output ([esp_io_expander_aw9523.c](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/io_expander/esp_io_expander_aw9523/esp_io_expander_aw9523.c#L155-L170)).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 10 firmware proofs reached it (6 with console checks, 9 with a golden picture) on 4 devices, of 13 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 2 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 1 guess marked in the code; none listed under Known discrepancies yet.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [linux: pinctrl/pinctrl-aw9523.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/pinctrl/pinctrl-aw9523.c)
- [esp-bsp: esp_io_expander_aw9523](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/io_expander/esp_io_expander_aw9523/esp_io_expander_aw9523.c)

## Devices using it (3 families, 3 variants)

[m5stack/cores3](../../../../../devices/m5stack/src/cores3), [m5stack/stackchan](../../../../../devices/m5stack/src/stackchan), [alientek/atk_dnesp32s3_box3](../../../../../devices/alientek/src/atk_dnesp32s3_box3)
