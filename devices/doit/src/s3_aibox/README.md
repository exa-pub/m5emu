# DOIT S3 AIBox (四博智联 AI 陪伴盒子)

ESP32-S3 board without a display; audio: unnamed.

Research records: `doit-s3-aibox` (fit partial). Not emulated yet.

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; flash size unknown, PSRAM unknown
- Display: none
- Audio: unnamed; mics: ? x PDM; duplex full, echo reference software-only

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/chips/src/soc/esp32_s3) |  |
| mic | [PDM mic (part not named)](../../../../crates/chips/src/audio/pdm_mic) | PDM |
| amp | [I2S amp (part not named)](../../../../crates/chips/src/audio/i2s_amp) | I2S |

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- product: https://github.com/78/xiaozhi-esp32/pull/309
- firmware: [xiaozhi board](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/doit-s3-aibox)

## Looks (from the research only)

- inputs: BUTTON3 GPIO10 (wake/interrupt, also BOOT_BUTTON_GPIO in code); BUTTON1 GPIO15 volume up; BUTTON2 GPIO9 volume down

## Confidence

low - Board code and PR #309 only (PR says PDM mic, common-anode LED). Mic part, amp part, flash/PSRAM size, battery unknown; no product page found.
