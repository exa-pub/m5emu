# CHSC5816

Chipsemi touch controller, I2C. Modelled in [mod.rs](mod.rs): the boot handshake, the one-point event, sleep.
Documented as the nearest relative with a driver of the [CHSC5432](../chsc5432/README.md); whether
they share a register map is unverified.

## For the model

- I2C 0x2E, 32-bit register addresses: boot state 0x20000018 ("CHSC" when booted), point event
  0x2000002C, command buffer 0x20000000 ([SensorLib](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvCHSC5816.hpp#L37)).
- m5emu: modelled.

## Known discrepancies

Guesses of the model:

- The boot state reads "CHSC" again at once after the host clears it.
- Byte 0 of the event and a pressed finger's event code read 0; pressure 0x20; a lift reads a
  count of 0.
- INT pulses low for 1 ms per 10 ms scan while touched and once at each change.
- After the sleep command the chip neither reports nor acknowledges until reset.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: none: no proof runs on a device that carries it ([coverage](../../../../../docs/coverage.json)).
- E3: 1 unit test in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 4 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [SensorLib: TouchDrvCHSC5816.cpp](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvCHSC5816.cpp)
