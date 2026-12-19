# ESP32-Korvo v1.1

ESP32 board without a display; audio: ES8311 + ES7210 + NS4150.

Research records: `espressif-esp32-korvo` (fit good). Emulated as `--device esp32-korvo` ([mod.rs](mod.rs), [device.toml](device.toml)): the
ES8311 into the NS4150 (PA_CTRL on GPIO 12), the ES7210 on I2S1, the sub-board's ring of 12
WS2812C and its six keys on the BT_ARRAY_ADC ladder. Its only image, ESP-Skainet's default
firmware of 2020 ([firmware.toml](firmware.toml), ESP-IDF v3.2), used to stop in m5emu right after
the bootloader: core 0 waited in `ets_delay_us` for the APLL's calibration to end (ESP-IDF's
`rtc_clk_apll_enable` polls OR_CAL_END, register 3 bit 7 of the APLL's analog block 6Dh, through
the ROM's `rom_i2c_readReg_Mask`), and m5emu's analog I2C bus read back what was written. With the
analog bus modelled (the ESP32's ANA block) the firmware sets up the codecs, loads WakeNet5 ("Hi
Lexin") and MultiNet and prints its banner; its I2S runs at 16 kHz once the APLL's frequency feeds
the I2S clock. The ES7210 sends its four ADCs as 16-bit TDM slots, which the ESP32 takes as 32-bit
stereo words, and its MIC3 hears the speaker (the board's AEC_ADC_MIC3), so the echo canceller gets
a true reference. Proven by that boot (console only: the board has no display) and by its reaction
to ESP-Skainet's own recording of "Hi Lexin" (`tests/audio/hilexin.wav`, fed with the script's
`micwav`): "Wake-up word detected." and the LED ring lights; another wake word ("Xiao Ai Tong
Xue") and silence do not wake it.

Known discrepancies: WakeNet5 here also wakes on ESP-Skainet's "Hi Jeson" and "Alexa" recordings
(it runs in its most sensitive mode, DET_MODE_90; whether the board does too is not known); the
order in which the ESP32 stores the TDM slots is derived from the firmware's reading of them; the
reference's level is the speaker's signal through MIC3's gain (the board's divider is not
modelled); the ladder's rest voltage (3.3 V) and the ES8311's address are guesses; the microSD
slot and the earphone jack are not modelled; the sub-board's size is an estimate.

## Summary

- SoC: ESP32 (ESP32-D0WD-V3), in ESP32-WROVER-E (16 MB flash, 8 MB PSRAM), 2 cores at 240 MHz; 16 MB flash, 8 MB quad PSRAM
- Display: none
- Audio: ES8311 + ES7210 + NS4150; mics: 3 x MSM381A3729H9BPC; duplex full, echo reference board-loopback (ES7210 MIC3 from the codec's output, per the schematic; wired in the model)

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32](../../../../crates/soc/esp32) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| mic | [MSM381A3729H9BPC](../../../../crates/chips/src/audio/msm381a3729h9bpc) | analog |
| power | [AP5056](../../../../crates/chips/src/power/ap5056) | none |

Other parts: CP2102N (USB-UART bridge); microSD slot (storage); PJ-393-A (earphone jack (PA muted on plug-in))

## Links

- product: https://github.com/espressif/esp-skainet/blob/master/docs/en/hw-reference/esp32/user-guide-esp32-korvo-v1.1.md
- schematic: https://dl.espressif.com/dl/schematics/ESP32-KORVO_V1.1_schematics.pdf
- schematic: https://dl.espressif.com/dl/schematics/ESP32-KORVO-MIC_V1.1_schematics.pdf
- firmware: [ESP-Skainet default firmware](https://github.com/espressif/esp-skainet/blob/master/tools/default_firmware/esp32_korvo_v1_1_fw_v0_1_20200323.bin)
- firmware: [ESP-Skainet](https://github.com/espressif/esp-skainet)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- inputs: button: 6 function buttons (PLAY, SET, VOL-, VOL+, MODE, REC) on an ADC ladder (BT_ARRAY_ADC), plus Reset and Boot; other: WS2812C (Worldsemi) - 12 addressable RGB LEDs on mic sub-board
- battery: optional Li-ion via battery port

## Confidence

high - Parts from user guide and schematics. Mic sub-board has 5 MSM381A3729H9BPC footprints (3 populated by default per guide; a 2-mic 55 mm option) and an MSM261D4030H1AP PDM footprint (not populated). PSRAM type 'quad' follows from WROVER-E. Charger maker not identified. No price found.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 3 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 3 with console checks, 0 with a golden recorded from the emulator; they reached 2 of 3 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
