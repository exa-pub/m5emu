# WDMomo ESP32-CGC

ESP32 board with a 128x128 TFT LCD (ST7735, SPI) display; audio: MAX98357 module. 2 variants below.

Research records: `wdmomo-esp32-cgc--esp32-cgc`, `wdmomo-esp32-cgc--esp32-cgc-144-1-44-plug-in` (fit poor). Emulated as `--device esp32-cgc` and `--device esp32-cgc-144` ([mod.rs](mod.rs),
[device.toml](device.toml)) on the classic ESP32: the 128 x 128 panel, the INMP441 and MAX98357
modules on I2S, BOOT and ASR keys, on the CGC-144 the inverted backlight and the charger's status
on GPIO 36. Proven with xiaozhi v2.6.0 (`wdmomo-esp32-cgc`, `wdmomo-esp32-cgc-144`): both boot to
the Wi-Fi configuration screen and play its prompt; BOOT starts the audio test.

Known discrepancies: the panel is taken to be an ST7735S with 132 x 132 of RAM, its glass at
(2, 1) turned half round, from xiaozhi's offsets and mirrors; the lamp on GPIO 12, the ASR-PRO
module and the battery ADC are not modelled; the CGC-144 is taken to be on USB and charging; the
plug-in dev board's module (and so the package) depends on the builder; the looks are guesses.

## Variants

### ESP32-CGC

- SoC: ESP32, in plug-in classic ESP32 dev board (30- or 38-pin), 2 cores at 240 MHz; 4 MB flash, PSRAM unknown
- Display: 128x128 TFT LCD (ST7735, SPI)
- Audio: MAX98357 module; mics: 1 x INMP441 module; duplex full, echo reference software-only

### ESP32-CGC-144 (1.44" plug-in)

- SoC: ESP32, 2 cores at 240 MHz; 4 MB flash, PSRAM unknown
- Display: 1.44" 128x128 TFT LCD
- Audio: unnamed; mics: 1 x I2S; duplex full, echo reference software-only

## Parts

| Function | Part | Bus | Only on |
| --- | --- | --- | --- |
| soc | [ESP32](../../../../crates/soc/esp32) |  |  |
| amp | [MAX98357A](../../../../crates/chips/src/audio/max98357a) | I2S | ESP32-CGC |
| mic | [INMP441](../../../../crates/chips/src/audio/inmp441) | I2S | ESP32-CGC |
| display | [ST7735](../../../../crates/chips/src/display/st7735s) | SPI | ESP32-CGC |
| modem | [ML307](../../../../crates/chips/src/radio/ml307) | UART (AT) | ESP32-CGC |
| mic | [I2S mic (part not named)](../../../../crates/chips/src/audio/i2s_mic) | I2S | ESP32-CGC-144 |
| amp | [I2S amp (part not named)](../../../../crates/chips/src/audio/i2s_amp) | I2S | ESP32-CGC-144 |

Other parts: ASR-PRO (optional offline wake-word module (maker not checked))

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- product: https://oshwhub.com/wdmomo/esp32-xiaozhi-kidpcb
- product: https://oshwhub.com/wdmomo/esp32-xiaozhi-kidpcb_copy
- product: https://www.wdmomo.fun:81/doc/index.html?file=001_%E8%AE%BE%E8%AE%A1%E9%A1%B9%E7%9B%AE/0001_%E5%B0%8F%E6%99%BAAI/003_ESP32-CGC-144%E6%8F%92%E7%BA%BF%E7%89%88%E5%B0%8F%E6%99%BAAI
- firmware: xiaozhi boards [esp32-cgc](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/wdmomo/esp32-cgc), [esp32-cgc-144](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/wdmomo/esp32-cgc-144)
- sources: [xiaozhi-esp32: esp32-cgc/config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/wdmomo/esp32-cgc/config.h), [xiaozhi-esp32: esp32-cgc/README.md](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/wdmomo/esp32-cgc/README.md), [xiaozhi-esp32: esp32-cgc-144/config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/wdmomo/esp32-cgc-144/config.h), [xiaozhi-esp32: esp32-cgc-144/esp32_cgc_144_board.cc](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/wdmomo/esp32-cgc-144/esp32_cgc_144_board.cc), [xiaozhi-esp32: esp32-cgc-144/README.md](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/wdmomo/esp32-cgc-144/README.md)

## Looks

- ESP32-CGC: inputs: BOOT button GPIO0; ASR button GPIO13 (ASR-PRO offline wake module socket); MCP demo lamp GPIO12
- ESP32-CGC: battery: 18650 holder
- ESP32-CGC-144 (1.44" plug-in): inputs: BOOT button GPIO0; ASR button GPIO13; MCP demo lamp GPIO12
- ESP32-CGC-144 (1.44" plug-in): battery: battery version ('电池款'): ADC battery monitor on GPIO36 (plug-in 'lite' build has none)

## Confidence

ESP32-CGC: medium - Pins from code; INMP441, MAX98357, ASR-PRO, 18650 and ML307R footprint from the oshwhub V1 page (BOM empty). It is a carrier for a plug-in ESP32 dev board, so module, flash and PSRAM depend on the builder. ASR-PRO maker not verified.; ESP32-CGC-144 (1.44" plug-in): low - Code only: the wdmomo.fun doc pages render with JavaScript and could not be read. Two builds in one folder (plug-in vs battery, via ESP32_CGC_144_lite). Mic/amp parts, module, flash/PSRAM unknown (4 MB / no PSRAM only firmware-implied).

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 2 of 2 devices ([firmware.toml](firmware.toml)), 2 with console checks, 2 with a golden recorded from the emulator; they reached 2 of 3 modelled parts, not max98357a ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 2 guesses marked in the code.
