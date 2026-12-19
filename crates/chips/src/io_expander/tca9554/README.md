# TCA9554

Texas Instruments IO expander, I2C, I2C address 0x20-0x27 (TCA9554A: 0x38-0x3F).

Modelled in m5emu: [mod.rs](mod.rs), one PCA953x model with the TCA9554/TCA9554A, PCA9557, TCA9555, XL9555 and XL9535 as variants.

## For the model

- 8-bit GPIO expander. Boards use it for LCD reset, power latches and amp enable.
- I2C address 0x20-0x27, TCA9554A 0x38-0x3F ([esp-bsp header](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/io_expander/esp_io_expander_tca9554/include/esp_io_expander_tca9554.h#L53-L87)).
- Four registers: 0 input, 1 output, 2 polarity, 3 configuration, 1 = input ([linux gpio-pca953x.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/gpio/gpio-pca953x.c#L35-L38), [esp-bsp .c](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/io_expander/esp_io_expander_tca9554/esp_io_expander_tca9554.c#L23-L29)). Has an interrupt output ([L126](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/gpio/gpio-pca953x.c#L126)).
- Power-on values: configuration 0xFF, output 0xFF, polarity 0x00 (esp-bsp assumes the first two, [L28-L29](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/io_expander/esp_io_expander_tca9554/esp_io_expander_tca9554.c#L28-L29); polarity from the datasheet, (unverified)).

## Known discrepancies

- The register pointer stays on the register written on the 8-pin parts and alternates within the register pair on the 16-pin parts (guess).
- Undriven pins read high, as with the internal pull-ups (guess).
- Polarity resets to 0x00 (README above: from the datasheet, unverified).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 42 firmware proofs reached it (18 with console checks, 42 with a golden picture) on 21 devices, of 51 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 4 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 3 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- [Datasheet (TI)](https://www.ti.com/lit/ds/symlink/tca9554.pdf)

## Reference drivers

- [esp-bsp: esp_io_expander_tca9554](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/io_expander/esp_io_expander_tca9554/esp_io_expander_tca9554.c)
- [linux: gpio/gpio-pca953x.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/gpio/gpio-pca953x.c)

## Devices using it (14 families, 20 variants)

[espressif/esp32_s3_korvo_2](../../../../../devices/espressif/src/esp32_s3_korvo_2), [espressif/esp32_s3_lcd_ev_board](../../../../../devices/espressif/src/esp32_s3_lcd_ev_board), [waveshare/esp32_s3_touch_amoled_1_75](../../../../../devices/waveshare/src/esp32_s3_touch_amoled_1_75), [waveshare/esp32_s3_touch_amoled_1_8](../../../../../devices/waveshare/src/esp32_s3_touch_amoled_1_8), [waveshare/esp32_s3_touch_lcd_1_46](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_1_46), [waveshare/esp32_s3_touch_lcd_1_85](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_1_85), [waveshare/esp32_s3_touch_lcd_3_49](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_3_49), [waveshare/esp32_s3_touch_lcd_3_5](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_3_5), [waveshare/esp32_s3_touch_lcd_4b](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_4b), [waveshare/esp32_c5_touch_lcd_1_69](../../../../../devices/waveshare/src/esp32_c5_touch_lcd_1_69), [waveshare/esp32_c6_epaper_1_54](../../../../../devices/waveshare/src/esp32_c6_epaper_1_54), [waveshare/esp32_c6_touch_amoled_1_43](../../../../../devices/waveshare/src/esp32_c6_touch_amoled_1_43), [waveshare/esp32_c6_touch_amoled_1_8](../../../../../devices/waveshare/src/esp32_c6_touch_amoled_1_8), [waveshare/esp32_touch_lcd_3_5](../../../../../devices/waveshare/src/esp32_touch_lcd_3_5)
