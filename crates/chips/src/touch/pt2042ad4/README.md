# PT2042AD4

Capacitive touch key IC (maker unknown).

## For the model

- On the Echo Pyramid it is said to be read through an STM32 co-processor; xiaozhi's board talks to that STM32 at I2C 0x1A for RGB and speaker but has no touch code ([xiaozhi](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/m5stack/atoms3r-echo-pyramid/atoms3r_echo_pyramid.cc#L30)). Touch path and registers unverified.
- m5emu: not modelled.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E0: not modelled; this directory documents the part for a future model.
- 3 proofs run on devices that carry it without a model ([catalog](../../../../../docs/catalog.md#chips)): they show only that firmware gets by without it.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [xiaozhi: atoms3r_echo_pyramid.cc](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/m5stack/atoms3r-echo-pyramid/atoms3r_echo_pyramid.cc) (STM32 side only)

## Devices using it (1 families, 1 variants)

[m5stack/atoms3r_echo_pyramid](../../../../../devices/m5stack/src/atoms3r_echo_pyramid)
