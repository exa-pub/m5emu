# Guition JC4827W543 4.3-inch ESP32-S3

ESP32-S3 board with a 4.3" 480x272 IPS LCD (NV3041A, QSPI) display; audio: NS4168.

Research records: `guition-jc4827w543` (fit poor). Not emulated yet.

## Summary

- SoC: ESP32-S3, in ESP32-S3-WROOM-1-N4R8, 2 cores at 240 MHz; 4 MB flash, 8 MB octal PSRAM
- Display: 4.3" 480x272 IPS LCD (NV3041A, QSPI); touch GT911 (Goodix), I2C 0x5D (C variant); resistive (N/R SKUs) uses an XPT-style RTP on SPI pins
- Audio: NS4168; duplex unknown, echo reference none

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/chips/src/soc/esp32_s3) |  |
| amp | [NS4168](../../../../crates/chips/src/audio/ns4168) | I2S |
| display | [NV3041A](../../../../crates/chips/src/display/nv3041a) | QSPI |
| touch | [GT911](../../../../crates/chips/src/touch/gt911) | I2C |
| power | [IP5306](../../../../crates/chips/src/power/ip5306) | I2C or none |

Other parts: microSD (TF) (SPI-mode SD)

## Links

- pinout: https://github.com/profi-max/JC4827W543_4.3inch_ESP32S3_board/blob/main/Docs/4.3%20inches%20IO%20pin%20distribution.pdf
- datasheet: https://github.com/profi-max/JC4827W543_4.3inch_ESP32S3_board/blob/main/Docs/JC4827W543%20Specifications-EN.pdf
- datasheet: https://github.com/profi-max/JC4827W543_4.3inch_ESP32S3_board/blob/main/Docs/NV_3041_A_Datasheet_V1_2_20221011.pdf
- datasheet: https://github.com/profi-max/JC4827W543_4.3inch_ESP32S3_board/blob/main/Docs/Nsiway-NS4168.pdf
- firmware: [xiaozhi board guition/jc4827w543 (builds guition-jc4827w543, -ext-amp)](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/guition/jc4827w543)
- firmware: [Guition vendor package (mirrored by profi-max)](https://github.com/profi-max/JC4827W543_4.3inch_ESP32S3_board)
- sources: [JC4827W543_4.3inch_ESP32S3_board: guition-jc4827w543/)](https://github.com/profi-max/JC4827W543_4.3inch_ESP32S3_board/blob/main/Docs/4.3%20inches%20IO%20pin%20distribution.pdf (saved ai.tmp/devices/details/src/group-3/guition-jc4827w543/))
- runnable images: [firmware.toml](firmware.toml)

## Looks

- inputs: BOOT button GPIO0 (shared with LCD TE); RESET button; SW1 on charger KEY (not readable); capacitive touch (C SKU)
- battery: Li-ion connector; ADC1_CH4/GPIO5 via 160k/220k (fitted, schematic says 33k/100k); no charge-status line

## Confidence

high - Vendor spec (Shenzhen Jingcai Intelligent) gives N4R8, 4 MB flash, 8 MB PSRAM, 480x272 IPS; it names the driver 'ST3401A', which conflicts with NV3041A used by all code and the bundled datasheet (likely a typo). IP5306 inferred from the vendor docs bundle, not from a schematic I read. Panel maker and price unknown. Census variant is the capacitive C SKU; N/R are resistive/no-touch SKUs.
