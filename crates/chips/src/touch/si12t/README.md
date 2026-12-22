# Si12T

Capacitive touch-key controller with twelve channels (maker unknown), I2C 0x68, on StackChan's
head. Modelled in [mod.rs](mod.rs).

## For the model

- Address 0x68, sensitivity 02h..07h, control 08h and 09h, channel enables 0Ah..0Fh, two bits of
  strength per channel from 10h
  ([M5Stack's driver](https://github.com/m5stack/StackChan/blob/1f49cfe8a7e77130f996eaeeeef251fe644f9d7e/firmware/main/hal/drivers/Si12T/Si12T.h)).
- The StackChan firmware reads register 10h every 50 ms and takes the strokes over the head's three
  zones as petting
  ([hal_head_touch.cpp](https://github.com/m5stack/StackChan/blob/1f49cfe8a7e77130f996eaeeeef251fe644f9d7e/firmware/main/hal/hal_head_touch.cpp)).

## Known discrepancies

- No datasheet is at hand: a touched channel always reads the highest of the three strengths,
  sensitivity and the control registers change nothing, registers reset to 0 (guesses).

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: 1 proof reached it (1 with console checks, 1 with a golden picture) on 1 device, of 4 on devices that carry it ([coverage](../../../../../docs/coverage.json)).
- E3: 1 unit test here; not reviewed whether their expected values come from the datasheet or from the model.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 1 entry under [Known discrepancies](#known-discrepancies).

## Reference drivers

- [M5Stack StackChan: Si12T.cpp](https://github.com/m5stack/StackChan/blob/1f49cfe8a7e77130f996eaeeeef251fe644f9d7e/firmware/main/hal/drivers/Si12T/Si12T.cpp)
