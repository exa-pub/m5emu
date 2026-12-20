# Espressif ESP32-S3-Korvo-2 V3.0

ESP32-S3 audio development board with the optional ESP32-S3-Korvo-2-LCD board (2.4" 320x240 TFT
LCD on SPI, touch); audio: ES8311 + ES7210 + NS4150. The guide covers V3.0; V3.1 is the current
revision.

Emulated as `--device esp32-s3-korvo-2` ([mod.rs](mod.rs), [device.toml](device.toml)), firmware
in [firmware.toml](firmware.toml). The pin table is at the top of mod.rs, from the ADF guide's
pin and IO-expander tables and esp-bsp `esp32_s3_korvo_2`. The LCD is reset and lit through the
TCA9554, which also carries the touch interrupt. An [RNDIS 4G dongle](../../../../crates/chips/src/radio/rndis_4g)
sits on the S3's USB pins (GPIO 19/20, "Reserve" in the ADF guide), with the OTG controller as a
host. Not modelled: the camera connector, the microSD slot (SDMMC).

## Summary

- SoC: ESP32-S3, in ESP32-S3-WROOM-1, 2 cores at 240 MHz; 16 MB flash, octal PSRAM (size not
  stated in the docs)
- Display: 2.4" 320x240 TFT LCD (ILI9341, SPI); touch TT21100 or GT911 (esp-bsp; the board
  manager detects it)
- Audio: ES8311 + ES7210 + NS4150; mics: 2 x MSM381A3729H9BPC; duplex full, echo reference board-loopback (ES7210 MIC3 from the codec's output, per the schematic; wired in the model)
- Camera: yes, sensor unnamed

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| mic | [MSM381A3729H9BPC](../../../../crates/chips/src/audio/msm381a3729h9bpc) | analog |
| display | [ILI9341](../../../../crates/chips/src/display/ili9341) | SPI |
| touch | [TT21100](../../../../crates/chips/src/touch/tt21100) | I2C |
| touch (alt) | [GT911](../../../../crates/chips/src/touch/gt911) | I2C |
| power | [AP5056](../../../../crates/chips/src/power/ap5056) | none |
| power | [ADC081C02x](../../../../crates/chips/src/power/adc081c02x) | I2C |
| ioexp | [TCA9554](../../../../crates/chips/src/io_expander/tca9554) | I2C |
| modem | [RNDIS 4G dongle](../../../../crates/chips/src/radio/rndis_4g) | USB host (GPIO19/20) |

Other parts: CP2102N (USB-UART bridge); microSD slot (1-bit) (storage)

## Links

- product: https://docs.espressif.com/projects/esp-adf/en/latest/design-guide/dev-boards/user-guide-esp32-s3-korvo-2-v3.0.html
- product: https://docs.espressif.com/projects/esp-adf/en/latest/design-guide/dev-boards/user-guide-esp32-s3-korvo-2.html
- schematic: https://dl.espressif.com/dl/schematics/SCH_ESP32-S3-KORVO-2_V3_0_20210918.pdf
- schematic: https://dl.espressif.com/dl/schematics/SCH_ESP32-S3-KORVO-2-LCD_V1.0_20210918.pdf
- firmware: [ESP-ADF](https://github.com/espressif/esp-adf) and its
  [examples](https://github.com/espressif/esp-adf/tree/master/examples),
  [esp-bsp](https://github.com/espressif/esp-bsp/tree/master/bsp/esp32_s3_korvo_2),
  [esp-board-manager](https://github.com/espressif/esp-board-manager/tree/main/esp_boards/esp32_s3_korvo_2_3),
  xiaozhi [v3.0](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/espressif/esp32-s3-korvo-2-v3.0)
  and [v3.0-rndis](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/espressif/esp32-s3-korvo-2-v3.0-rndis)
- sources: ADF user guides [V3.0](https://github.com/espressif/esp-adf/blob/master/docs/en/multimedia-boards/dev-boards/user-guide-esp32-s3-korvo-2-v3.0.rst)
  and [LCD](https://github.com/espressif/esp-adf/blob/master/docs/en/multimedia-boards/dev-boards/user-guide-esp32-s3-korvo-2-lcd.rst),
  [board-manager sdkconfig](https://github.com/espressif/esp-board-manager/blob/main/esp_boards/esp32_s3_korvo_2_3/sdkconfig.defaults.board),
  [xiaozhi config.h](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/espressif/esp32-s3-korvo-2-v3.0/config.h),
  [xiaozhi PR 1655](https://github.com/78/xiaozhi-esp32/pull/1655)

## Looks

- keys: REC, MUTE, PLAY, SET, VOL-, VOL+ on an ADC ladder, plus Boot and Reset; touch on the
  optional LCD board
- battery: optional single-cell Li-ion (3.7 V) socket

## Known discrepancies

- The LCD board's panel is modelled as an ILI9342C: the ADF guide says ILI9341, but every driver
  uses it 320 columns wide and sends the ILI9342's C8h. xiaozhi's release image is built for the
  ST7789 280 x 240 LCD board (its default Kconfig choice) and draws turned and offset on it.
- The key ladder is taken to rest at 3.3 V.
- PSRAM is taken as 8 MB; the guides name only "ESP32-S3-WROOM-1" without an ordering code.
- Where the RNDIS 4G dongle's VBUS comes from is not documented; it is taken as supplied by the
  board.
- The touch IC is known from the BSP only; the camera sensor is not fixed; the fuel-gauge entry
  is a plain ADC whose function is inferred from its placement.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 3 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 3 with a golden (recorded here); they reached 6 of 7 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 3 unit tests.
- E1: 3 guesses marked in the code.
