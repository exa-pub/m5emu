# XL9535

XINLUDA IO expander, I2C, I2C address 0x20-0x27.

Modelled in m5emu by the PCA953x model in [tca9554](../tca9554/mod.rs) ([mod.rs](mod.rs) selects the variant).

## For the model

- 16-bit GPIO expander; LilyGO drives it with the same driver as XL9555 (Xl95x5), so the TCA9535/9555 register map applies (see [XL9555](../xl9555/README.md)).
- T-Display-P4 uses address 0x20 ([xiaozhi t_display_p4_config.h](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/lilygo/t-display-p4/t_display_p4_config.h#L160), [lilygo-t-display-p4.cc](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/lilygo/t-display-p4/lilygo-t-display-p4.cc#L62-L63)). The full 0x20-0x27 range is (unverified).

## Known discrepancies

- The register pointer stays on the register written on the 8-pin parts and alternates within the register pair on the 16-pin parts (guess).
- Undriven pins read high, as with the internal pull-ups (guess).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 7 firmware proofs reached it (6 with console checks, 7 with a golden picture) on 2 devices, of 7 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 4 unit tests of the shared model ([tca9554](../tca9554)); none for this variant.
- E3 (robustness): `tests/fuzz.rs` sends the shared model ([tca9554](../tca9554)) any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 2 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [esp-bsp: esp_io_expander_tca95xx_16bit](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/io_expander/esp_io_expander_tca95xx_16bit/esp_io_expander_tca95xx_16bit.c)
- [xiaozhi: lilygo/t-display-p4](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/lilygo/t-display-p4/lilygo-t-display-p4.cc)

## Devices using it (2 families, 2 variants)

[dfrobot/unihiker_k10](../../../../../devices/dfrobot/src/unihiker_k10), [lilygo/t_display_p4](../../../../../devices/lilygo/src/t_display_p4)
