# IT8951

ITE e-paper timing controller with its own image memory and LUT engines; the host reaches it
over SPI (or I80). Modelled in [mod.rs](mod.rs): the SPI host interface with its preamble words
and HRDY, the commands M5EPD and M5GFX use (SYS_RUN, STANDBY, SLEEP, REG_RD, REG_WR, LD_IMG,
LD_IMG_AREA, LD_IMG_END, DPY_AREA, DPY_BUF_AREA, VCOM, GET_DEV_INFO), image loads in 2, 4 and
8 bits per pixel turned by the load's rotation into a byte-per-pixel buffer, display updates
by mode (INIT white, DU / DU4 / A2 black and white, the rest 16 grey levels), LUTAFSR while an
update runs.

## For the model

- M5EPD's driver: preambles 6000h / 0000h / 1000h, one dummy word before read data, `write32` of a data preamble and a pixel word, LD_IMG_AREA with mode `endian << 8 | bpp << 4 | rotate`, DPY_BUF_AREA (x, y, w, h, mode, address low, high), LUTAFSR polled before an update, image buffer 0x1236E0 ([M5EPD_Driver.cpp](https://github.com/m5stack/M5EPD/blob/ef1be61debdd8a93873b081f54363945c00c4056/src/M5EPD_Driver.cpp), [IT8951_Defines.h](https://github.com/m5stack/M5EPD/blob/ef1be61debdd8a93873b081f54363945c00c4056/src/utility/IT8951_Defines.h)).
- M5GFX's driver: GET_DEV_INFO at init (width, height, buffer address), 4-bit big-endian pixels packed by x within aligned words, rotation counted counter-clockwise ([Panel_IT8951.inl](https://github.com/m5stack/M5GFX/blob/504242a08f9f0518455596316cd83e92c66aeb10/src/lgfx/v1/panel/Panel_IT8951.inl)).
- M5GFX's M5Paper detection: HRDY reads low with the reset (the supply) asserted, rises within 1024 ms after, and GET_DEV_INFO answers 960 x 540 ([esp32_d0wdq6.inl](https://github.com/m5stack/M5GFX/blob/504242a08f9f0518455596316cd83e92c66aeb10/src/board_detect/m5/esp32_d0wdq6.inl#L849)).
- m5emu: modelled.

## Known discrepancies

Guesses of the model:

- Update times: INIT 2 s, GC16 / GL16 / GLR16 / GLD16 450 ms, DU 260 ms, DU4 and A2 120 ms; the picture changes at the end of an update, without the flashing.
- HRDY rises 100 ms after the supply comes and the reset ends, and is never held low while the controller runs.
- Little-endian 4-bit words carry the leftmost pixel in bits 3..0; the 3-bit mode is taken as 4-bit.
- GET_DEV_INFO's firmware and LUT version strings are empty; the memory burst commands are accepted and ignored; the image memory is lost with the supply (the glass keeps its picture).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 3 firmware proofs reached it (3 with console checks, 3 with a golden picture) on 1 device, of 3 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 4 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any command and data stream without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 4 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [M5EPD](https://github.com/m5stack/M5EPD/blob/ef1be61debdd8a93873b081f54363945c00c4056/src/M5EPD_Driver.cpp)
- [M5GFX Panel_IT8951](https://github.com/m5stack/M5GFX/blob/504242a08f9f0518455596316cd83e92c66aeb10/src/lgfx/v1/panel/Panel_IT8951.inl)
