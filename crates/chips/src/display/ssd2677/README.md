# SSD2677

Solomon Systech e-paper controller with a UC81xx-like command set and two bits per pixel, SPI.
Modelled as the `SSD2677` variant of [../uc81xx.rs](../uc81xx.rs): the 2-bit data RAM of 10h,
Panel Setting, Power ON / OFF, Display Refresh with its parameter, the revision and temperature
reads, the waveform chosen by a forced temperature (E6h, A5h), Deep Sleep and BUSY_N.

## For the model

- Seeed's driver ([ssd2677.c](https://github.com/Seeed-Projects/OSHW-reTerminal-Sticky/blob/53b67d8536bb187f5a456912ef1a6912155e01d3/examples/esp-idf/components/seeed_epaper/driver/ssd2677.c)): init PSR 2Fh 0Eh, CDI 77h, resolution 0320h x 02A8h; a frame is 800x480 at 2 bits per pixel into 10h (a monochrome bit 1 becomes 11b; a differential frame is the old bit then the new bit); refresh `04h`, `12h 00h`, power off `02h 00h`; the waveform is latched with `E0h 12h`, `E6h <temperature>`, `A5h`, the temperature read with 40h.
- The panel probe reads 70h: 07h means SSD2677, anything else SSD1677 ([epaper_panel.c](https://github.com/Seeed-Projects/OSHW-reTerminal-Sticky/blob/53b67d8536bb187f5a456912ef1a6912155e01d3/examples/esp-idf/components/seeed_epaper/epaper_panel.c#L1065)).
- Four-level codes: 00b black, 10b dark grey, 01b light grey, 11b white (`gray4_nibble_to_ssd2677_pixel`, same file).
- m5emu: modelled. No device uses it yet: the reTerminal Sticky is emulated with its SSD1677 panel.

## Known discrepancies

Guesses of the model:

- The waveforms: at a forced temperature with bit 7 set (below 0 °C, the slots Seeed's driver picks for full and four-level refreshes) a 2-bit code is a grey level; otherwise it is the old and the new pixel and the new one shows.
- Busy times: power on 100 ms, off 50 ms, a refresh 1.5 s with a four-level waveform, 0.4 s otherwise. The temperature sensor reads 25 °C.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: none: no proof runs on a device that carries it ([coverage](../../../../../docs/coverage.json)).
- E3: 6 unit tests of the shared model ([uc81xx](../uc81xx.rs)); none for this variant.
- E3 (robustness): `tests/fuzz.rs` sends the shared model ([uc81xx](../uc81xx.rs)) any command and data stream without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 2 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [Seeed seeed_epaper ssd2677.c](https://github.com/Seeed-Projects/OSHW-reTerminal-Sticky/blob/53b67d8536bb187f5a456912ef1a6912155e01d3/examples/esp-idf/components/seeed_epaper/driver/ssd2677.c)
