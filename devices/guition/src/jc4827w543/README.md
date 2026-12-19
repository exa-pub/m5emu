# Guition JC4827W543 4.3-inch ESP32-S3

ESP32-S3 board with a 4.3" 480x272 IPS LCD (NV3041A, QSPI) display; audio: NS4168.

Research records: `guition-jc4827w543` (fit poor). Emulated as `--device jc4827w543` (C,
capacitive), `--device jc4827w543r` (R, resistive) and `--device jc4827w543n` (N, no touch)
([mod.rs](mod.rs), [device.toml](device.toml)): NV3041A on QSPI, GT911 or XPT2046, NS4168,
microSD and BOOT. Proven with the vendor's stock firmware of each variant (boots to its LVGL demo
launcher; on the R a touch opens a demo) and xiaozhi v2.6.0 (`guition-jc4827w543`, to its WiFi
configuration screen).

Known discrepancies: the board is drawn as in the vendor's photo (profi-max's mirror of the
vendor package, `Pictures/1-1.jpg`: the panel's flex cable at the bottom), where the stock
firmware (MADCTL 00h) is upright; xiaozhi (C0h, MX | MY) then shows upside down, as on the board
held that way. Neither firmware is wrong: Arduino_GFX (`Arduino_NV3041A.cpp` L41-43) and
LovyanGFX (`Panel_NV3041A.inl` L112-113) call C0h rotation 0 and 00h rotation 2, and the vendor's
own Arduino LVGL demo (`LvglWidgets.ino` L63) and xiaozhi's driver use rotation 0, i.e. the board
held with the flex cable on top; the stock image is built for the other way up. The battery divider on GPIO 5 reads the cell of the board's power model (80 % at start, set
from the page's power tab); the R variant's resistive panel reads as the vendor's stock R image maps it (both axes falling
left to right and top to bottom; each panel has its own range); the panel's TE on GPIO 0, the charger and the optional INMP441 are not modelled; the microSD's MOSI/MISO are taken from the resistive-touch example, the vendor table
labels them the other way round; the NS4168 is taken to play the left slot.

## Summary

- SoC: ESP32-S3, in ESP32-S3-WROOM-1-N4R8, 2 cores at 240 MHz; 4 MB flash, 8 MB octal PSRAM
- Display: 4.3" 480x272 IPS LCD (NV3041A, QSPI); touch GT911 (Goodix), I2C 0x5D (C variant); resistive (N/R SKUs) uses an XPT-style RTP on SPI pins
- Audio: NS4168; duplex unknown, echo reference none

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| amp | [NS4168](../../../../crates/chips/src/audio/ns4168) | I2S |
| display | [NV3041A](../../../../crates/chips/src/display/nv3041a) | QSPI |
| touch | [GT911](../../../../crates/chips/src/touch/gt911) | I2C |
| touch (R) | [XPT2046](../../../../crates/chips/src/touch/xpt2046) | SPI |
| power | [IP5306](../../../../crates/chips/src/power/ip5306) | I2C or none |

Other parts: microSD (TF) (SPI-mode SD)

## Links

- pinout: https://github.com/profi-max/JC4827W543_4.3inch_ESP32S3_board/blob/main/Docs/4.3%20inches%20IO%20pin%20distribution.pdf
- datasheet: https://github.com/profi-max/JC4827W543_4.3inch_ESP32S3_board/blob/main/Docs/JC4827W543%20Specifications-EN.pdf
- datasheet: https://github.com/profi-max/JC4827W543_4.3inch_ESP32S3_board/blob/main/Docs/NV_3041_A_Datasheet_V1_2_20221011.pdf
- datasheet: https://github.com/profi-max/JC4827W543_4.3inch_ESP32S3_board/blob/main/Docs/Nsiway-NS4168.pdf
- firmware: [xiaozhi board guition/jc4827w543 (builds guition-jc4827w543, -ext-amp)](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/guition/jc4827w543)
- firmware: [Guition vendor package (mirrored by profi-max)](https://github.com/profi-max/JC4827W543_4.3inch_ESP32S3_board)
- sources: [JC4827W543_4.3inch_ESP32S3_board: guition-jc4827w543/)](https://github.com/profi-max/JC4827W543_4.3inch_ESP32S3_board/blob/main/Docs/4.3%20inches%20IO%20pin%20distribution.pdf)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- inputs: BOOT button GPIO0 (shared with LCD TE); RESET button; SW1 on charger KEY (not readable); capacitive touch (C SKU)
- battery: Li-ion connector; ADC1_CH4/GPIO5 via 160k/220k (fitted, schematic says 33k/100k); no charge-status line

## Confidence

high - Vendor spec (Shenzhen Jingcai Intelligent) gives N4R8, 4 MB flash, 8 MB PSRAM, 480x272 IPS; it names the driver 'ST3401A', which conflicts with NV3041A used by all code and the bundled datasheet (likely a typo). IP5306 inferred from the vendor docs bundle, not from a schematic I read. Panel maker and price unknown. Census variant is the capacitive C SKU; N/R are resistive/no-touch SKUs.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 5 proofs on 3 of 3 devices ([firmware.toml](firmware.toml)), 2 with console checks, 5 with a golden recorded from the emulator; they reached 3 of 4 modelled parts, not sdcard ([coverage](../../../../docs/coverage.json)).
- E3: 3 unit tests.
- E1: 2 guesses marked in the code.
