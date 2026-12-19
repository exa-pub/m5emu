# DOIT S3 AIBox (四博智联 AI 陪伴盒子)

ESP32-S3 companion box without a display: a PDM microphone, an I2S amplifier, a common-anode LED
and three keys. Known from the board code and its
[pull request](https://github.com/78/xiaozhi-esp32/pull/309) only; no product page.

Emulated as `--device doit-s3-aibox` ([mod.rs](mod.rs), [device.toml](device.toml)): the PDM
microphone, the I2S amplifier, the common-anode LED and the three keys. Firmware:
[firmware.toml](firmware.toml).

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

- [xiaozhi board](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/doit-s3-aibox)

## Looks

- inputs: BUTTON3 GPIO 10 (wake and interrupt, also BOOT_BUTTON_GPIO in the code); BUTTON1
  GPIO 15 volume up; BUTTON2 GPIO 9 volume down

## Known discrepancies

- Microphone and amplifier are unnamed generic parts.
- What GPIO 48 (driven high at start) switches is unknown.
- The looks are guesses (no photo or drawing); the memory sizes and the battery are unknown.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 0 with a golden (recorded here); they reached 2 of 2 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 1 guess marked in the code.
