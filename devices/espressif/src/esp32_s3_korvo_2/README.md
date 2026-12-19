# Espressif ESP32-S3-Korvo-2 V3.0

`esp32-s3-korvo-2`, an ESP32-S3 device with the ESP32-S3-Korvo-2-LCD board: a 2.4" 320x240 TFT LCD
on SPI; audio: ES8311 + ES7210 + NS4150.

- Product page: <https://docs.espressif.com/projects/esp-adf/en/latest/design-guide/dev-boards/user-guide-esp32-s3-korvo-2-v3.0.html>
- Description and looks: [device.toml](device.toml); official firmware: [firmware.toml](firmware.toml)
- Parts on pins and wiring: [mod.rs](mod.rs) (pin table at its top; from the ADF guide's pin and
  IO-expander tables and esp-bsp `esp32_s3_korvo_2`)

Emulated: the esp-brookesia chatbot (esp-board-manager) boots to its UI with the LCD selected,
reset and lit through the TCA9554, and the touch interrupt read through it. xiaozhi v2.6.0 is
built for the LCD board with an ST7789 280 x 240 (its default Kconfig choice) and draws turned and
offset on the modelled panel. Its RNDIS build finds an [RNDIS 4G dongle](../../../../crates/chips/src/radio/rndis_4g)
on the S3's USB pins (GPIO19/20, "Reserve" in the ADF guide) with the OTG controller as a host,
gets its address by DHCP through it and reaches the network (`rndis` proof; with the host's
network, the activation code). Guesses: the panel is taken as an ILI9342C (the ADF guide says
ILI9341, but every driver treats it as 320 columns wide and sends the ILI9342's C8h); the key
ladder rests at 3.3 V; 8 MB PSRAM; the dongle is supplied with the board (its VBUS source is not
documented). Not modelled: the camera connector, the microSD slot (SDMMC).

## Summary

- SoC: ESP32-S3, in ESP32-S3-WROOM-1 (16 MB flash, octal PSRAM; size not stated in docs), 2 cores at 240 MHz; 16 MB flash, PSRAM unknown
- Display: 2.4" 320x240 TFT LCD (ILI9341, SPI); touch TT21100 or GT911 (esp-bsp; board manager uses auto-detect)
- Audio: ES8311 + ES7210 + NS4150; mics: 2 x MSM381A3729H9BPC; duplex full, echo reference board-loopback (ES7210 MIC3 from the codec's output, per the schematic; wired in the model)
- Camera: yes, sensor unnamed
- Note: Same hardware; the RNDIS build only changes networking (group 1).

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
- firmware: [ESP-ADF](https://github.com/espressif/esp-adf)
- firmware: [esp-bsp esp32_s3_korvo_2](https://github.com/espressif/esp-bsp/tree/master/bsp/esp32_s3_korvo_2)
- firmware: [esp-board-manager esp32_s3_korvo_2_3](https://github.com/espressif/esp-board-manager/tree/main/esp_boards/esp32_s3_korvo_2_3)
- firmware: [xiaozhi esp32-s3-korvo-2-v3.0](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/espressif/esp32-s3-korvo-2-v3.0)
- firmware: [xiaozhi esp32-s3-korvo-2-v3.0-rndis](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/espressif/esp32-s3-korvo-2-v3.0-rndis)
- sources: [esp-adf: dev-boards/user-guide-esp32-s3-korvo-2-v3.0.rst](https://github.com/espressif/esp-adf/blob/master/docs/en/multimedia-boards/dev-boards/user-guide-esp32-s3-korvo-2-v3.0.rst), [esp-adf: dev-boards/user-guide-esp32-s3-korvo-2-lcd.rst](https://github.com/espressif/esp-adf/blob/master/docs/en/multimedia-boards/dev-boards/user-guide-esp32-s3-korvo-2-lcd.rst), [esp-board-manager: esp32_s3_korvo_2_3/sdkconfig.defaults.board](https://github.com/espressif/esp-board-manager/blob/main/esp_boards/esp32_s3_korvo_2_3/sdkconfig.defaults.board), [xiaozhi-esp32: esp32-s3-korvo-2-v3.0/config.h](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/espressif/esp32-s3-korvo-2-v3.0/config.h), [github.com](https://github.com/78/xiaozhi-esp32/pull/1655)
- firmware: [ESP-ADF examples](https://github.com/espressif/esp-adf/tree/master/examples) (demo)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- inputs: button: 6 keys REC, MUTE, PLAY, SET, VOL-, VOL+ on ADC ladder, plus Boot and Reset; touch: TT21100 / GT911 - on optional ESP32-S3-Korvo-2-LCD board
- battery: optional single-cell Li-ion (3.7 V) socket

## Confidence

medium - Audio parts, mics, AEC path, IO expander from guide and schematic (high). PSRAM size unconfirmed (board-manager sdkconfig: 16 MB flash, octal PSRAM). Display and touch are on the optional Korvo-2-LCD board (ILI9341 per ADF guide; touch IC per BSP only). Camera sensor not fixed. Fuel-gauge entry is a plain ADC, function inferred from placement. Guide covers V3.0; V3.1 is the current revision. Merge check: the esp-adf V3.0 and V3.1 user guides (docs/en/multimedia-boards/dev-boards/) name only "ESP32-S3-WROOM-1" without an ordering code, so PSRAM size stays null.

## Known discrepancies

- ESP32-S3-Korvo-2: its LCD board's panel is modelled as an ILI9342C (the guide says ILI9341; the
  drivers use it 320 columns wide); xiaozhi's release image is built for the ST7789 LCD board.
- Where the RNDIS 4G dongle's VBUS comes from is not documented.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 3 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 3 with a golden (recorded here); they reached 6 of 7 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 3 unit tests.
- E1: 3 guesses marked in the code.
