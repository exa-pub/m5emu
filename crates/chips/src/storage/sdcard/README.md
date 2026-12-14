# SD card (SPI mode)

SD Association (standard), SPI.

## For the model

- microSD card in SPI mode. Modelled in m5emu (Core, Core2).
- ESP-IDF init order: CMD0, CMD8 (SEND_IF_COND), CMD59 (CRC on), then ACMD41 / CMD58, CID (CMD10), CSD (CMD9), CMD16, SCR ([sdmmc_init.c](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/sdmmc/sdmmc_init.c#L90-L148)); command numbers in [sd_protocol_defs.h](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/sdmmc/include/sd_protocol_defs.h#L35-L74). Arduino SD sends CMD0 twice, then CMD59, CMD8, ACMD41 ([sd_diskio.cpp](https://github.com/espressif/arduino-esp32/blob/be0049511f7f67be1066225726345b70769339ad/libraries/SD/src/sd_diskio.cpp#L505-L512)).
- CRC: off by default in SPI mode, but both ESP-IDF and Arduino turn it on with CMD59 (retrying once), so the card then checks CRC7 on commands and CRC16 on data ([sdmmc_sd.c](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/sdmmc/sdmmc_sd.c#L642-L660), [sd_diskio.cpp](https://github.com/espressif/arduino-esp32/blob/be0049511f7f67be1066225726345b70769339ad/libraries/SD/src/sd_diskio.cpp#L569-L579)).
- Data tokens: 0xFE starts a block (reads, single write), 0xFC starts a multi-block write block, 0xFD stops it; CMD12 stops a multi-block read ([sdspi_private.h](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/esp_driver_sdspi/src/sdspi_private.h#L18-L23)). SDHC cards take block addresses, SDSC byte addresses ([sd_diskio.cpp](https://github.com/espressif/arduino-esp32/blob/be0049511f7f67be1066225726345b70769339ad/libraries/SD/src/sd_diskio.cpp#L283)).

## Datasheets / specifications

- [SD Physical Layer Simplified Specification](https://www.sdcard.org/downloads/pls/)

## Reference drivers

- [esp-idf: sdmmc/sdmmc_init.c](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/sdmmc/sdmmc_init.c) and [esp_driver_sdspi/src/sdspi_host.c](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/esp_driver_sdspi/src/sdspi_host.c)
- [arduino-esp32: SD/src/sd_diskio.cpp](https://github.com/espressif/arduino-esp32/blob/be0049511f7f67be1066225726345b70769339ad/libraries/SD/src/sd_diskio.cpp) (what M5 Arduino firmware runs)

## Devices using it

[m5stack/basic](../../../../../devices/m5stack/src/basic), [m5stack/core2](../../../../../devices/m5stack/src/core2)
