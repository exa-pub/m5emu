# MPR121

NXP capacitive touch sensor, I2C.

## For the model

- 12-electrode capacitive key sensor (keys, not a panel). I2C 0x5A-0x5D set by the ADDR pin (datasheet); 0x5A is the Adafruit default ([Adafruit](https://github.com/adafruit/Adafruit_MPR121/blob/e4abfcd40be1ed471b6ab0280b133f0d8ab23c25/Adafruit_MPR121.h#L30)).
- Touch status at 0x00/0x01, filtered data from 0x04, electrode config (ECR) at 0x5E, soft reset by writing 0x63 to 0x80; after reset CONFIG2 (0x5D) reads 0x24, which Adafruit uses as the presence check ([Adafruit](https://github.com/adafruit/Adafruit_MPR121/blob/e4abfcd40be1ed471b6ab0280b133f0d8ab23c25/Adafruit_MPR121.cpp#L65)).
- m5emu: not modelled.

## Datasheets

- [Datasheet (NXP)](https://www.nxp.com/docs/en/data-sheet/MPR121.pdf)

## Reference drivers

- [adafruit/Adafruit_MPR121](https://github.com/adafruit/Adafruit_MPR121/blob/e4abfcd40be1ed471b6ab0280b133f0d8ab23c25/Adafruit_MPR121.cpp)
- [linux: mpr121_touchkey.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/input/keyboard/mpr121_touchkey.c)

## Devices using it (1 families, 1 variants)

[micimike/nest_mini_drop_in](../../../../../devices/micimike/src/nest_mini_drop_in)
