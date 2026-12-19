# ESP32-S3-Korvo-1

ESP32-S3 board without a display; audio: ES8311 + ES7210 + NS4150.

Research records: `espressif-esp32-s3-korvo-1` (fit ideal). Emulated as `--device esp32-s3-korvo-1` ([mod.rs](mod.rs), [device.toml](device.toml)): the
ES8311 with the NS4150, the ES7210 on the second I2S port, the 12 WS2812C. Proven with
ESP-Skainet's default firmware: it loads its wake-word and command models and starts detecting,
refreshing the LED string (its only input is speech).

Known discrepancies: the function keys' two ADC ladders (pins and voltages not in the sources at
hand), the microSD card in SDMMC mode, the headphone jack's detection and the battery are not
modelled; the LED string's pin (GPIO 19) is where the firmware routes the RMT; the sub-board's
size and the places of its parts are estimates.

## Summary

- SoC: ESP32-S3, in ESP32-S3-WROOM-1 with ESP32-S3R8 and 16 MB flash, 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: none
- Audio: ES8311 + ES7210 + NS4150; mics: 3 x MSM381A3729H9BPC; duplex full, echo reference board-loopback (ES7210 MIC3 from the codec's output, per the schematic; wired in the model)

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| mic | [MSM381A3729H9BPC](../../../../crates/chips/src/audio/msm381a3729h9bpc) | analog |
| power | [AP5056](../../../../crates/chips/src/power/ap5056) | none |

Other parts: CP2102N (USB-UART bridge); SLG4R44067 (programmable mixed-signal IC on mute path (SLG_MUTE_STATE net)); microSD slot (SPI) (storage); PJ-393-A (headphone jack)

## Links

- product: https://github.com/espressif/esp-skainet/blob/master/docs/en/hw-reference/esp32s3/user-guide-korvo-1.md
- schematic: https://dl.espressif.com/dl/schematics/SCH_ESP32-S3-Korvo-1_V6_20211201.pdf
- schematic: https://dl.espressif.com/dl/schematics/SCH_ESP32-KORVO-MIC_V1_1_20200316A.pdf
- firmware: [ESP-Skainet](https://github.com/espressif/esp-skainet)
- firmware: [esp-bsp esp32_s3_korvo_1](https://github.com/espressif/esp-bsp/tree/master/bsp/esp32_s3_korvo_1)
- firmware: [ESP-Skainet default firmware](https://raw.githubusercontent.com/espressif/esp-skainet/master/tools/default_firmware/default_firmware_ESP32-S3-Korvo-1) (factory; file has no extension; flash at 0x0)
- firmware: [ESP-Skainet examples](https://github.com/espressif/esp-skainet/tree/master/examples) (demo)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- inputs: button: 6 function buttons on ESP32-Korvo-Mic sub-board (ADC ladders BT_ARRAY_ADC/BT_ARRAY_ADC_2), mic-mute button, Reset, Boot; other: WS2812C (Worldsemi) - 12 addressable RGB LEDs
- battery: optional Li-ion via 2-pin socket (>1000 mAh recommended)

## Confidence

high - Parts from user guide and schematics; sub-board identical to ESP32-Korvo v1.1 (PDM mic footprint MSM261D4030H1AP not populated). SLG4R44067 maker/function inferred from net names only. Charger maker not identified. Not to be confused with ESP32-S31-Korvo-1.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 0 with a golden recorded from the emulator; they reached 2 of 3 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
