# SD card

SD Association (standard), SPI or SD (CMD and DAT0..3).

## For the model

- microSD card in SPI mode (Core, Core2 and the other boards with the card on an SPI bus) and in SD mode on the SoC's SD/MMC host (ESP32-S3, ESP32-P4: `Board::with_sd_card`). One card answers either way: CMD0 with CS low puts it in SPI mode until it loses power (Physical Layer Simplified Specification 7.2).
- SD mode: the card's states (idle, ready, ident, stby, tran, data, rcv), its RCA, R1/R2/R3/R6/R7 responses and the card status's CURRENT_STATE as ESP-IDF reads it ([sd_protocol_defs.h](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/sdmmc/include/sd_protocol_defs.h)); ACMD6 sets one or four data lines, CMD6 offers high speed (SDR25) in group 1; long responses carry CSD/CID bits 127:0 (CRC in 7:1), which `MMC_RSP_BITS` reads unshifted. Init order in SD mode: CMD0, CMD8, CMD5 (no answer from a memory card), ACMD41, CMD2, CMD3, CMD9, CMD7, ACMD51, CMD6, ACMD6, ACMD13 ([sdmmc_init.c](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/sdmmc/sdmmc_init.c#L90-L195)).
- ESP-IDF init order: CMD0, CMD8 (SEND_IF_COND), CMD59 (CRC on), then ACMD41 / CMD58, CID (CMD10), CSD (CMD9), CMD16, SCR ([sdmmc_init.c](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/sdmmc/sdmmc_init.c#L90-L148)); command numbers in [sd_protocol_defs.h](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/sdmmc/include/sd_protocol_defs.h#L35-L74). Arduino SD sends CMD0 twice, then CMD59, CMD8, ACMD41 ([sd_diskio.cpp](https://github.com/espressif/arduino-esp32/blob/be0049511f7f67be1066225726345b70769339ad/libraries/SD/src/sd_diskio.cpp#L505-L512)).
- CRC: off by default in SPI mode, but both ESP-IDF and Arduino turn it on with CMD59 (retrying once), so the card then checks CRC7 on commands and CRC16 on data ([sdmmc_sd.c](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/sdmmc/sdmmc_sd.c#L642-L660), [sd_diskio.cpp](https://github.com/espressif/arduino-esp32/blob/be0049511f7f67be1066225726345b70769339ad/libraries/SD/src/sd_diskio.cpp#L569-L579)).
- Data tokens: 0xFE starts a block (reads, single write), 0xFC starts a multi-block write block, 0xFD stops it; CMD12 stops a multi-block read ([sdspi_private.h](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/esp_driver_sdspi/src/sdspi_private.h#L18-L23)). SDHC cards take block addresses, SDSC byte addresses ([sd_diskio.cpp](https://github.com/espressif/arduino-esp32/blob/be0049511f7f67be1066225726345b70769339ad/libraries/SD/src/sd_diskio.cpp#L283)).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 63 firmware proofs reached it (31 with console checks, 56 with a golden picture) on 40 devices, of 153 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 6 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E2: the facts under *For the model* cite pinned drivers or datasheets.

## Datasheets / specifications

- [SD Physical Layer Simplified Specification](https://www.sdcard.org/downloads/pls/)

## Reference drivers

- [esp-idf: sdmmc/sdmmc_init.c](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/sdmmc/sdmmc_init.c) and [esp_driver_sdspi/src/sdspi_host.c](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/esp_driver_sdspi/src/sdspi_host.c)
- [arduino-esp32: SD/src/sd_diskio.cpp](https://github.com/espressif/arduino-esp32/blob/be0049511f7f67be1066225726345b70769339ad/libraries/SD/src/sd_diskio.cpp) (what M5 Arduino firmware runs)

## Devices using it

[m5stack/basic](../../../../../devices/m5stack/src/basic), [m5stack/core2](../../../../../devices/m5stack/src/core2)
