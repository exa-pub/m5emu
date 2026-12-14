# SSD16xx (exact IC unverified)

Solomon Systech display controller, SPI.

## For the model

- E-paper controller over SPI with a BUSY pin; firmware writes a frame to RAM, then triggers a refresh and waits on BUSY. The research could not pin the exact SSD16xx part.
- m5emu: not modelled.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [ZinggJM/GxEPD2](https://github.com/ZinggJM/GxEPD2)

## Devices using it (2 families, 2 variants)

[maza_ai/esp32_s3](../../../../../devices/maza_ai/src/esp32_s3), [maza_ai/esp32_s31](../../../../../devices/maza_ai/src/esp32_s31)
