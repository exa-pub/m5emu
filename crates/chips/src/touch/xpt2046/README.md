# XPT2046

XPTEK resistive touch controller, SPI. Modelled in [mod.rs](mod.rs) at the pin level (CS, SCLK/DIN/DOUT,
PENIRQ), with a calibration from panel coordinates to ADC counts. The board kit's SPI bus has no
slave kind for it yet, so devices cannot wire it.

## For the model

- ADS7846-compatible: a control byte (start bit 7, channel in bits 6-4, see [linux](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/input/touchscreen/ads7846.c#L167)) followed by a 12-bit result left-aligned in the next 16 clocks.
- LovyanGFX sends 0x91 (Y), 0xB1 (Z1), 0xD1 (X), 0xC1 (Z2) and ends with 0x80 to power down; it skips reading while PENIRQ is high ([LovyanGFX](https://github.com/lovyan03/LovyanGFX/blob/6b09d5c3bec906ad1b4b736ef5bb0060f097cdf9/src/lgfx/v1/touch/Touch_XPT2046.inl#L68)).
- m5emu: modelled — 12/8-bit conversions, overlapped 16-clock reads, PENIRQ per PD0.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 1 firmware proof reached it (1 with console checks, 1 with a golden picture) on 1 device, of 1 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 3 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any SPI transfer without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 3 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- [Datasheet (BuyDisplay copy)](https://www.buydisplay.com/download/ic/XPT2046.pdf)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Known discrepancies

Guesses of the model:

- Default calibration 200..3900 on both axes, panel X on the X channel (`Calibration` sets
  other ranges and swaps the axes).
- With no touch X and Y read 0, Z1 0 and Z2 4095; a touch reads Z1 1200 and Z2 2400.
  Temperature reads 0x300, battery 0x800, auxiliary 0; single-ended and differential modes
  read alike.
- CS high abandons a conversion; there is no conversion time (BUSY is the one zero bit before
  the result).

## Reference drivers

- [LovyanGFX: Touch_XPT2046.inl](https://github.com/lovyan03/LovyanGFX/blob/6b09d5c3bec906ad1b4b736ef5bb0060f097cdf9/src/lgfx/v1/touch/Touch_XPT2046.inl)
- [linux: ads7846.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/input/touchscreen/ads7846.c)
- [atanisoft/esp_lcd_touch_xpt2046](https://github.com/atanisoft/esp_lcd_touch_xpt2046) (not checked)

## Devices using it (2 families, 2 variants)

[xiaozhi_vietnam/dtd](../../../../../devices/xiaozhi_vietnam/src/dtd), [xiaozhi_vietnam/nvt](../../../../../devices/xiaozhi_vietnam/src/nvt)
