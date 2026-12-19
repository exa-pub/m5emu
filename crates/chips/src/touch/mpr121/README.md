# MPR121

NXP capacitive touch sensor, I2C. Modelled in [mod.rs](mod.rs): status, filtered data and baselines of twelve
electrodes, the stop-mode write lock, soft reset, IRQ. There is no host-facing trait for
capacitive keys yet, so the generic board offers no control for it.

## For the model

- 12-electrode capacitive key sensor (keys, not a panel). I2C 0x5A-0x5D set by the ADDR pin (datasheet); 0x5A is the Adafruit default ([Adafruit](https://github.com/adafruit/Adafruit_MPR121/blob/e4abfcd40be1ed471b6ab0280b133f0d8ab23c25/Adafruit_MPR121.h#L30)).
- Touch status at 0x00/0x01, filtered data from 0x04, electrode config (ECR) at 0x5E, soft reset by writing 0x63 to 0x80; after reset CONFIG2 (0x5D) reads 0x24, which Adafruit uses as the presence check ([Adafruit](https://github.com/adafruit/Adafruit_MPR121/blob/e4abfcd40be1ed471b6ab0280b133f0d8ab23c25/Adafruit_MPR121.cpp#L65)).
- m5emu: modelled.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: none: no proof runs on a device that carries it ([coverage](../../../../../docs/coverage.json)).
- E3: 2 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 4 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- [Datasheet (NXP)](https://www.nxp.com/docs/en/data-sheet/MPR121.pdf)

## Known discrepancies

Guesses of the model:

- An untouched electrode's filtered data reads 672; a touch lowers it by three touch thresholds
  (at least 12); baselines stay at the untouched value.
- Stop mode is ECR bits 5:0 all zero; registers other than ECR and GPIO written while running
  are ignored; status, data and baselines cannot be written.
- IRQ goes low when the touch status changes and returns high when 0x00 or 0x01 is read.
- Registers other than CONFIG1/CONFIG2 reset to 0. Proximity, out-of-range status,
  auto-configuration results and the GPIO function are not modelled.

## Reference drivers

- [adafruit/Adafruit_MPR121](https://github.com/adafruit/Adafruit_MPR121/blob/e4abfcd40be1ed471b6ab0280b133f0d8ab23c25/Adafruit_MPR121.cpp)
- [linux: mpr121_touchkey.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/input/keyboard/mpr121_touchkey.c)

## Devices using it (1 families, 1 variants)

[micimike/nest_mini_drop_in](../../../../../devices/micimike/src/nest_mini_drop_in)
