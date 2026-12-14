# SD card (SPI mode)

SD Association (standard), SPI.

## For the model

- microSD card in SPI mode: CMD0/CMD8/ACMD41 init, CMD17/CMD24 block read/write, CRC optional in SPI mode. Modelled in m5emu (Core, Core2).

## Datasheets / specifications

- [SD Physical Layer Simplified Specification](https://www.sdcard.org/downloads/pls/)

## Reference drivers

- [esp-idf: sdmmc/sdmmc_cmd.c](https://github.com/espressif/esp-idf/blob/master/components/sdmmc/sdmmc_cmd.c)
- [esp-idf: src/sdspi_host.c](https://github.com/espressif/esp-idf/blob/master/components/esp_driver_sdspi/src/sdspi_host.c)

## Devices using it

[m5stack/core](../../../../../devices/m5stack/src/core), [m5stack/core2](../../../../../devices/m5stack/src/core2)
