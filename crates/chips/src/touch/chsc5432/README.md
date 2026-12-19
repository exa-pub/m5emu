# CHSC5432

Chipsemi touch controller (maker inferred from the CHSC prefix, unverified), I2C.

## For the model

- No driver for the CHSC5432 found in SensorLib, LovyanGFX, M5GFX, esp-bsp, esp-iot-solution or xiaozhi; address and registers unverified.
- Nearest relative with a driver: the CHSC5816 at I2C 0x2E with 32-bit register addresses ([SensorLib](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvCHSC5816.hpp#L37)); whether the CHSC5432 shares it is unverified.
- m5emu: not modelled. The [CHSC5816 model](../chsc5816/README.md) is the candidate if the register map turns out to be shared.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E0: not modelled; this directory documents the part for a future model.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [SensorLib: TouchDrvCHSC5816.cpp](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvCHSC5816.cpp) (sibling part)

## Devices using it (1 families, 1 variants)

[alientek/atk_dnesp32s3_box3](../../../../../devices/alientek/src/atk_dnesp32s3_box3)
