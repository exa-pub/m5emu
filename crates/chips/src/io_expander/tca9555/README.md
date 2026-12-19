# TCA9555

Texas Instruments IO expander, I2C, I2C address 0x20-0x27.

Modelled in m5emu by the PCA953x model in [tca9554](../tca9554/mod.rs) ([mod.rs](mod.rs) selects the variant).

## For the model

- 16-bit GPIO expander.
- I2C address 0x20-0x27 ([esp-bsp header](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/io_expander/esp_io_expander_tca95xx_16bit/include/esp_io_expander_tca95xx_16bit.h#L63-L70)).
- Eight registers: input 0/1, output 2/3, polarity 4/5, configuration 6/7 (1 = input); configuration and output reset to 0xFFFF ([esp-bsp .c](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/io_expander/esp_io_expander_tca95xx_16bit/esp_io_expander_tca95xx_16bit.c#L23-L29), [SensorLib XL9555 map](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/expander/IoExpanderXL9555.hpp#L360-L367)). Linux drives it as a 16-line PCA953x with interrupt ([gpio-pca953x.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/gpio/gpio-pca953x.c#L99)).

## Known discrepancies

- The register pointer stays on the register written on the 8-pin parts and alternates within the register pair on the 16-pin parts (guess).
- Undriven pins read high, as with the internal pull-ups (guess).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 6 firmware proofs reached it (6 with console checks, 3 with a golden picture) on 2 devices, of 6 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 4 unit tests of the shared model ([tca9554](../tca9554)); none for this variant.
- E3 (robustness): `tests/fuzz.rs` sends the shared model ([tca9554](../tca9554)) any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 2 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- [Datasheet (TI)](https://www.ti.com/lit/ds/symlink/tca9555.pdf)

## Reference drivers

- [esp-bsp: esp_io_expander_tca95xx_16bit](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/io_expander/esp_io_expander_tca95xx_16bit/esp_io_expander_tca95xx_16bit.c)
- [linux: gpio/gpio-pca953x.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/gpio/gpio-pca953x.c)

## Devices using it (2 families, 2 variants)

[seeed/sensecap_watcher](../../../../../devices/seeed/src/sensecap_watcher), [waveshare/esp32_s3_audio_board](../../../../../devices/waveshare/src/esp32_s3_audio_board)
