# SSD2683

Solomon Systech e-paper controller, SPI.

## For the model

- The Zectrix 4.2" board drives a 400x300 panel with UC81xx-style commands (00h, E9h, 40h read back over the 3-wire data line, E0h/E6h/A5h temperature, 10h with 2 bits a pixel, 04h, 12h 00h, 02h 00h) and an 83h partial window ([Zectrix demo `zectrix_epd.cc`](https://github.com/itopinion/zectrix-note4-epd-demo/blob/ca285c98ed0641f86780edb1f5ec77b0335fe649/components/zectrix_epd/zectrix_epd.cc)); xiaozhi sends the same plus SSD16xx-style 44h/45h/4Eh/4Fh full-glass windows ([xiaozhi](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/zectrix/zectrix-s3-epaper-4.2/custom_lcd_display.cc#L754)).
- m5emu: [mod.rs](mod.rs), a variant of [uc81xx.rs](../uc81xx.rs). Guesses: PON 100 ms, POF 50 ms, a refresh 400 ms; the 44h..4Fh windows ignored; the external-waveform and 16-grey modes shown by the new bit; 70h answers nothing.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 2 firmware proofs reached it (2 with console checks, 2 with a golden picture) on 1 device, of 2 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 6 unit tests of the shared model ([uc81xx](../uc81xx.rs)); none for this variant.
- E3 (robustness): `tests/fuzz.rs` sends the shared model ([uc81xx](../uc81xx.rs)) any command and data stream without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [Zectrix: zectrix_epd (MIT)](https://github.com/itopinion/zectrix-note4-epd-demo/tree/ca285c98ed0641f86780edb1f5ec77b0335fe649/components/zectrix_epd)

- [xiaozhi: zectrix-s3-epaper-4.2/custom_lcd_display.cc](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/zectrix/zectrix-s3-epaper-4.2/custom_lcd_display.cc)

## Devices using it (1 families, 1 variants)

[zectrix/s3_epaper_4_2](../../../../../devices/zectrix/src/s3_epaper_4_2)
