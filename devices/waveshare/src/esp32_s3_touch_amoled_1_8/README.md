# Waveshare ESP32-S3-Touch-AMOLED-1.8

ESP32-S3 board with a 1.8" 368x448 AMOLED (CO5300, QSPI) display; audio: ES8311 + NS4150B. 2 variants below.

Research records: `waveshare-esp32-s3-touch-amoled-1.8--v2-co5300`, `waveshare-esp32-s3-touch-amoled-1.8--v1-sh8601` (fit good, ideal). Emulated as `--device esp32-s3-touch-amoled-1.8-v2` (CO5300, CST820) and
`--device esp32-s3-touch-amoled-1.8` (SH8601, FT3168) ([mod.rs](mod.rs),
[device.toml](device.toml)): the AMOLED and touch panel, the AXP2101, the TCA9554 holding the
panels' resets, the ES8311 with the NS4150B, the PCF85063A, the QMI8658, the BOOT and PWR keys.
Proven with Waveshare's V2 factory firmware (its launcher; a tap opens Calculator) and with
xiaozhi v2.6.0's two builds (Wi-Fi setup screen; BOOT starts the audio test).

Known discrepancies: which of the TCA9554's EXIO0..2 resets what is not documented (xiaozhi
pulses all three; EXIO1 is taken for the AMOLED, EXIO2 for the touch panel) and EXIO4 is taken to
be the PWR key as on the AMOLED-1.75; the AXP2101's start-up programming is a guess; the microSD
card in SDMMC mode is not modelled; places of the keys and ports are estimates.

## Common to all variants

- SoC: ESP32-S3R8, 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Audio: ES8311 + NS4150B; mics: 1 x analog MEMS; duplex full, echo reference codec-internal

## Variants

### V2 (CO5300)

- Display: 1.8" 368x448 AMOLED (CO5300, QSPI); touch CST820 (Hynitron)

### V1 (SH8601)

- Display: 1.8" 368x448 AMOLED (SH8601, QSPI); touch FT3168 (FocalTech)

## Parts

| Function | Part | Bus | Only on |
| --- | --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |  |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |  |
| display | [CO5300](../../../../crates/chips/src/display/co5300) | QSPI | V2 |
| touch | [CST820](../../../../crates/chips/src/touch/cst820) | I2C | V2 |
| power | [AXP2101](../../../../crates/chips/src/power/axp2101) | I2C |  |
| ioexp | [TCA9554](../../../../crates/chips/src/io_expander/tca9554) | I2C |  |
| rtc | [PCF85063A](../../../../crates/chips/src/rtc/pcf85063a) | I2C |  |
| imu | [QMI8658](../../../../crates/chips/src/motion/qmi8658) | I2C |  |
| display | [SH8601](../../../../crates/chips/src/display/sh8601) | QSPI | V1 |
| touch | [FT3168](../../../../crates/chips/src/touch/ft3168) | I2C | V1 |

Other parts: W25Q128JVSIQ (16 MB SPI flash); TF card slot (SD over SPI)

## Links

- firmware to test with: [firmware.toml](firmware.toml)
- product: https://www.waveshare.com/esp32-s3-touch-amoled-1.8.htm
- wiki: https://docs.waveshare.com/ESP32-S3-Touch-AMOLED-1.8
- wiki: https://www.waveshare.com/wiki/ESP32-S3-Touch-AMOLED-1.8
- schematic: https://files.waveshare.com/wiki/ESP32-S3-Touch-AMOLED-1.8/ESP32-S3-Touch-AMOLED-1.8.pdf
- datasheet: https://files.waveshare.com/wiki/common/SH8601A0_DataSheet_Preliminary_V0.0_UCS_191107_1_.pdf
- datasheet: https://files.waveshare.com/wiki/common/FT3168.pdf
- firmware: [Waveshare demos (examples/arduino-v2 for V2)](https://github.com/waveshareteam/ESP32-S3-Touch-AMOLED-1.8)
- firmware: [ESP-IDF BSP waveshare/esp32_s3_touch_amoled_1_8](https://components.espressif.com/components/waveshare/esp32_s3_touch_amoled_1_8)
- firmware: [esp-brookesia board](https://github.com/espressif/esp-brookesia/tree/master/hal/brookesia_hal_boards/boards/waveshare)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-s3-touch-amoled-1.8-v2)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-s3-touch-amoled-1.8)

## Looks

- black watch-style case 37.6 x 45.2 x 15.0 mm, visible 28.70 x 34.94 mm; right edge: BOOT (top), USB-C, PWR (bottom) per the back label; left edge: microSD slot, speaker slit, mic hole (estimate from the photo); [dimensions](https://docs.waveshare.com/ESP32-S3-Touch-AMOLED-1.8#dimensions)
- V2 (CO5300): inputs: BOOT button (GPIO0); PWR button (AXP2101 PWRON); capacitive touch; IMU QMI8658C (QST)
- V2 (CO5300): battery: MX1.25 2-pin 3.7 V Li-po header (PH1.25 on schematic), RTC backup battery pads
- V1 (SH8601): inputs: BOOT button (GPIO0); PWR button (AXP2101 PWRON); capacitive touch; IMU QMI8658C (QST)
- V1 (SH8601): battery: MX1.25 2-pin 3.7 V Li-po header (PH1.25 on schematic), RTC backup battery pads

## Confidence

V2 (CO5300): high - Board parts from the single 1.8 schematic (U2 ESP32-S3R8, U3 W25Q128JVSIQ, U5 QMI8658C, U6 PCF85063ATL, U7 TCA9554PWR, U9 ES8311, U10 NS4150B; U4 AXE534124 is a Panasonic FPC connector); no separate V2 schematic published. V2 = CO5300 + CST820 per Waveshare docs and repo README (version told apart by the label on the back); only the panel module changes, pins identical, V2 needs a 16 px column offset (xiaozhi DISPLAY_OFFSET_X 16, Arduino_CO5300 col offset 16). xiaozhi drives CST820 with the cst816s driver. Mic and speaker parts unlabeled.; V1 (SH8601): high - Schematic read (same board as V2). SH8601 + FT3168 per the old wiki and the docs version note. xiaozhi V1 config drives touch with the ft5x06 driver (FT3168 compatible), no column offset. Mic and speaker parts unlabeled.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 3 proofs on 2 of 2 devices ([firmware.toml](firmware.toml)), 2 with console checks, 3 with a golden recorded from the emulator; they reached 9 of 10 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 3 guesses marked in the code.
