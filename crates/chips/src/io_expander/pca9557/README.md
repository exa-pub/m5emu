# PCA9557

NXP IO expander, I2C, I2C address 0x18-0x1F.

Modelled in m5emu by the PCA953x model in [tca9554](../tca9554/mod.rs) ([mod.rs](mod.rs) selects the variant).

## For the model

- 8-bit GPIO expander with the TCA9554 register layout (0 input, 1 output, 2 polarity, 3 configuration) but no interrupt output ([linux gpio-pca953x.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/gpio/gpio-pca953x.c#L35-L38), no PCA_INT at [L101](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/gpio/gpio-pca953x.c#L101)).
- Polarity register resets to 0xF0 (upper four inputs read inverted) is (unverified; datasheet). Linux clears it at probe, xiaozhi never writes it.
- I2C address: szpi-esp32s3 uses 0x19 and writes output 0x01=0x03, configuration 0x03=0xF8 ([xiaozhi lichuang_dev_board.cc](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/lckfb/szpi-esp32s3/lichuang_dev_board.cc#L22-L33), [L89](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/lckfb/szpi-esp32s3/lichuang_dev_board.cc#L89)). The 0x18-0x1F range is (unverified).

## Known discrepancies

- Polarity resets to 0xF0 (unverified, see above); no INT output; IO0 is modelled push-pull (guess).
- The register pointer stays on the register written on the 8-pin parts and alternates within the register pair on the 16-pin parts (guess).
- Undriven pins read high, as with the internal pull-ups (guess).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 6 firmware proofs reached it (5 with console checks, 6 with a golden picture) on 3 devices, of 6 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 4 unit tests of the shared model ([tca9554](../tca9554)); none for this variant.
- E3 (robustness): `tests/fuzz.rs` sends the shared model ([tca9554](../tca9554)) any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 3 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- [Datasheet (NXP)](https://www.nxp.com/docs/en/data-sheet/PCA9557.pdf)

## Reference drivers

- [linux: gpio/gpio-pca953x.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/gpio/gpio-pca953x.c)
- [xiaozhi: lckfb/szpi-esp32s3](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/lckfb/szpi-esp32s3/lichuang_dev_board.cc)

## Devices using it (3 families, 3 variants)

[lckfb/szpi_esp32_s3](../../../../../devices/lckfb/src/szpi_esp32_s3), [rymcu/bigsmart](../../../../../devices/rymcu/src/bigsmart), [zhengchen/ai_camera](../../../../../devices/zhengchen/src/ai_camera)
