# JD79653A

Fitipower e-paper controller with the UltraChip UC81xx command set, SPI; the driver of Good
Display's 1.54" 200x200 GDEW0154M09. Modelled as the `GDEW0154M09` variant of
[../uc81xx.rs](../uc81xx.rs): Panel Setting (OTP or register waveform, black-and-white or
black-white-red mode, scan directions), the two data RAMs 10h / 13h, Partial In / Out and its
window, Display Refresh, Power ON / OFF, Deep Sleep, the revision read and BUSY_N.

## For the model

- Panel GDEW0154M09, controller JD79653A ([GxEPD2_154_M09.h](https://github.com/ZinggJM/GxEPD2/blob/master/src/epd/GxEPD2_154_M09.h#L5-L6)), 200x200, measured busy times: power on 206 ms, power off 62 ms, full refresh 924 ms, partial 324 ms ([L28-L31](https://github.com/ZinggJM/GxEPD2/blob/master/src/epd/GxEPD2_154_M09.h#L28-L31)).
- M5GFX's driver: init with PSR DFh 0Eh then FFh 0Eh (register waveform) and its LUTs, data through Partial In and a window `91h 90h HRST HRED VRST VRED 01h`, refresh 12h, CDI C7h / D7h for inverted / normal, deep sleep `07h A5h` ([Panel_GDEW0154M09](https://github.com/m5stack/M5GFX/blob/504242a08f9f0518455596316cd83e92c66aeb10/src/lgfx/v1/panel/Panel_GDEW0154M09.hpp#L77)).
- The Core Ink autodetect reads 70h and takes `id & 0xFFFF00FF == 0x00F00000` for this panel (lots read 0x00F00000 and 0x00F01600) after 2Fh failed to read the GDEW0154D67's 0x00010001 ([M5GFX 0.2.10 M5GFX.cpp L791-L803](https://github.com/m5stack/M5GFX/blob/0.2.10/src/M5GFX.cpp#L791-L803)).
- The M5Core-Ink library before M5GFX: init list with the OTP waveform, old picture into 10h, new into 13h, refresh, `waitbusy(1000)` ([Ink_eSPI.cpp](https://github.com/m5stack/M5Core-Ink/blob/8276d8b/src/utility/Ink_eSPI.cpp)).
- m5emu: modelled.

## Known discrepancies

Guesses of the model:

- Refresh length with the register waveform: 20 ms per frame of the VCOM LUT, read as groups of seven bytes (phase lengths in bytes 1..4, repeat count in byte 5), plus 85 ms; this reproduces GxEPD2's two measured times. With the OTP waveform 924 ms.
- The glass changes at the end of a refresh, without the flashing of a full one; the border (VBD) and the LUTs other than VCOM are not interpreted.
- BUSY_N stays high in deep sleep.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 3 firmware proofs reached it (3 with console checks, 3 with a golden picture) on 1 device, of 3 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 6 unit tests of the shared model ([uc81xx](../uc81xx.rs)); none for this variant.
- E3 (robustness): `tests/fuzz.rs` sends the shared model ([uc81xx](../uc81xx.rs)) any command and data stream without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 3 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- No official datasheet from the maker linked yet (Good Display publishes the GDEW0154M09 sheet with the panel).

## Reference drivers

- [GxEPD2_154_M09](https://github.com/ZinggJM/GxEPD2/blob/master/src/epd/GxEPD2_154_M09.cpp)
- [M5GFX Panel_GDEW0154M09](https://github.com/m5stack/M5GFX/blob/504242a08f9f0518455596316cd83e92c66aeb10/src/lgfx/v1/panel/Panel_GDEW0154M09.inl)
