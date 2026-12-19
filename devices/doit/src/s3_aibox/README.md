# DOIT S3 AIBox (四博智联 AI 陪伴盒子)

ESP32-S3 board without a display; audio: unnamed.

Research records: `doit-s3-aibox` (fit partial). Emulated as `--device doit-s3-aibox` ([mod.rs](mod.rs), [device.toml](device.toml)): the PDM
microphone, the I2S amplifier, the common-anode LED and the three keys. Proven with xiaozhi
v2.6.0 (`doit-s3-aibox`): it boots into Wi-Fi configuration and plays its prompt; the talk key
starts the audio test.

Known discrepancies: microphone and amplifier are unnamed generic parts; what GPIO 48 (driven
high at start) switches is unknown; the looks are guesses (no photo or drawing).

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; flash size unknown, PSRAM unknown
- Display: none
- Audio: unnamed; mics: ? x PDM; duplex full, echo reference software-only

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| mic | [PDM mic (part not named)](../../../../crates/chips/src/audio/pdm_mic) | PDM |
| amp | [I2S amp (part not named)](../../../../crates/chips/src/audio/i2s_amp) | I2S |

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- product: https://github.com/78/xiaozhi-esp32/pull/309
- firmware: [xiaozhi board](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/doit-s3-aibox)

## Looks

- inputs: BUTTON3 GPIO10 (wake/interrupt, also BOOT_BUTTON_GPIO in code); BUTTON1 GPIO15 volume up; BUTTON2 GPIO9 volume down

## Confidence

low - Board code and PR #309 only (PR says PDM mic, common-anode LED). Mic part, amp part, flash/PSRAM size, battery unknown; no product page found.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 0 with a golden recorded from the emulator; they reached 2 of 2 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 1 guess marked in the code.
