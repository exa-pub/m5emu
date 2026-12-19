# ESP32-Korvo v1.1

ESP32 microphone-array board without a display, for ESP-Skainet's speech recognition; a mic
sub-board carries the microphones, a ring of LEDs and keys; audio: ES8311 + ES7210 + NS4150.

Emulated as `--device esp32-korvo` ([mod.rs](mod.rs), [device.toml](device.toml)): the ES8311 into
the NS4150 (PA_CTRL on GPIO 12), the ES7210 on I2S1, the sub-board's ring of 12 WS2812C and its
six keys on the BT_ARRAY_ADC ladder. Firmware: [firmware.toml](firmware.toml) (ESP-Skainet's
default firmware, ESP-IDF v3.2, waking on "Hi Lexin"). It needs the ESP32's analog I2C bus (the
APLL's calibration) and the APLL's frequency as the I2S clock. The ES7210 sends its four ADCs as
16-bit TDM slots, which the ESP32 takes as 32-bit stereo words.

## Summary

- SoC: ESP32 (ESP32-D0WD-V3), in ESP32-WROVER-E, 2 cores at 240 MHz; 16 MB flash, 8 MB quad PSRAM
- Display: none
- Audio: ES8311 + ES7210 + NS4150; mics: 3 x MSM381A3729H9BPC; duplex full, echo reference
  board-loopback (ES7210 MIC3 from the codec's output, per the schematic; wired in the model)
- Mic sub-board: 5 MSM381A3729H9BPC footprints (3 populated by default; a 2-mic 55 mm option) and
  an MSM261D4030H1AP PDM footprint (not populated)

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32](../../../../crates/soc/esp32) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| mic | [MSM381A3729H9BPC](../../../../crates/chips/src/audio/msm381a3729h9bpc) | analog |
| power | [AP5056](../../../../crates/chips/src/power/ap5056) | none |

Other parts: CP2102N (USB-UART bridge); microSD slot; PJ-393-A (earphone jack, the PA muted on
plug-in)

## Links

- user guide: https://github.com/espressif/esp-skainet/blob/master/docs/en/hw-reference/esp32/user-guide-esp32-korvo-v1.1.md
- schematic: https://dl.espressif.com/dl/schematics/ESP32-KORVO_V1.1_schematics.pdf
- schematic: https://dl.espressif.com/dl/schematics/ESP32-KORVO-MIC_V1.1_schematics.pdf
- sources: [ESP-Skainet](https://github.com/espressif/esp-skainet)

## Looks

- keys: 6 function keys (PLAY, SET, VOL-, VOL+, MODE, REC) on an ADC ladder (BT_ARRAY_ADC), plus
  Reset and Boot; 12 WS2812C RGB LEDs on the mic sub-board
- battery: optional Li-ion through the battery port

## Known discrepancies

- WakeNet5 here also wakes on ESP-Skainet's "Hi Jeson" and "Alexa" recordings (it runs in its
  most sensitive mode, DET_MODE_90; whether the board does too is not known).
- The order in which the ESP32 stores the TDM slots is derived from the firmware's reading of
  them.
- The reference's level is the speaker's signal through MIC3's gain (the board's divider is not
  modelled).
- The ladder's rest voltage (3.3 V) and the ES8311's address are guesses.
- The microSD slot and the earphone jack are not modelled.
- The sub-board's size is an estimate.
- The charger's maker is not identified.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 3 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 3 with console checks, 0 with a golden (recorded here); they reached 2 of 3 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
