# FutureProofHomes Satellite1 (Core board + HAT)

ESP32-S3 board without a display; audio: PCM5122 + TAS2780.

Research records: `futureproofhomes-satellite1` (fit ideal). Not emulated yet: its ESP32-S3
controls the XU316 over SPI (and flashes it that way), which the
[xu316](../../../../crates/chips/src/dsp/xu316) model, built for the I2C control of the Home
Assistant Voice PE and the ReSpeaker Lite, does not have; its ESPHome image also enables BLE,
whose controller the S3 emulates only with the application ELF.

What a model needs (the image is v0.2.2-beta.2, ESPHome 2026.10.2, for XMOS firmware v1.1.0;
`satellite1.h` L12-54, `satellite1.cpp` L256-326, L387-530 of FutureProofHomes/Satellite1-ESPHome):
an SPI slave on CLK 12, MOSI 11, MISO 13, CS 10 (mode 3), reset on GPIO 4, that answers each
full-duplex frame `[resource, command, length, payload…]` with 7 (busy) or a status report
`[1, 0, status ×10]` (byte 0 = 1 ready, bytes 1..3 the GPIO ports: the Up/Down keys and the
mute switch), reads in a second frame answered `[23, 0, payload…]`, the protocol version (resource
0, 80h → 11h) and a 5-byte firmware version equal to the image's embedded one — otherwise the
image erases and rewrites the XMOS's boot flash over the same bus; then the I2S port with the
XMOS as clock source (MCLK 16, BCLK 8, LRCK 7), the PCM5122 (0x4D), TAS2780 (0x3F), AHT20,
LTR-303, FUSB302B (no model) and the 24-LED ring on GPIO 21.

## Summary

- SoC: ESP32-S3, in ESP32-S3 N16R8 (exact module part not confirmed), 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: none
- Audio: PCM5122 + TAS2780; mics: 4 x CMM-4030DT-261280-TR; duplex full, echo reference dsp

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [PCM5122](../../../../crates/chips/src/audio/pcm5122) | I2C + I2S |
| amp | [TAS2780](../../../../crates/chips/src/audio/tas2780) | I2C + I2S |
| mic | [CMM-4030DT-261280](../../../../crates/chips/src/audio/cmm_4030dt_261280) | PDM |
| power | [FUSB302B](../../../../crates/chips/src/power/fusb302b) | I2C |
| dsp | [XU316](../../../../crates/chips/src/dsp/xu316) | I2S + I2C/SPI |
| sensor | [LTR-303ALS](../../../../crates/chips/src/sensor/ltr_303als) | I2C |
| sensor | [AHT20](../../../../crates/chips/src/sensor/aht20) | I2C |

Other parts: W25Q64JV (XMOS flash (8 MB)); WS2812E-1313 (LED ring, 24 LEDs per vendor docs); LD2410 / LD2450 (optional) (mmWave presence)

## Links

- product: https://futureproofhomes.net/
- wiki: https://docs.futureproofhomes.net/satellite1-introduction/
- schematic: https://github.com/FutureProofHomes/Satellite1-Hardware/blob/main/hat/rev6.1hatSCH.pdf
- schematic: https://github.com/FutureProofHomes/Satellite1-Hardware/blob/main/core/rev5.1coreSCH.pdf
- firmware: [Satellite1-ESPHome](https://github.com/FutureProofHomes/Satellite1-ESPHome)
- firmware: [Satellite1-XMOS firmware](https://github.com/FutureProofHomes/Satellite1-XMOS)
- sources: [FutureProofHomes/Satellite1-Hardware](https://github.com/FutureProofHomes/Satellite1-Hardware), [Satellite1-ESPHome: config](https://github.com/FutureProofHomes/Satellite1-ESPHome/tree/develop/config), [Documentation: docs/satellite1-introduction.md](https://github.com/FutureProofHomes/Documentation/blob/main/docs/satellite1-introduction.md), [Documentation: docs/satellite1-faqs.md](https://github.com/FutureProofHomes/Documentation/blob/main/docs/satellite1-faqs.md), [cnx-software.com](https://www.cnx-software.com/2025/05/16/satellite1-dev-kit-is-an-home-assistant-compatible-diy-voice-assistant-with-esp32-s3-module-xmos-xu316-audio-processor/) (+1 more in the research)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- 3D: [STEP of core, HAT, shim and shoe boards](https://github.com/FutureProofHomes/Satellite1-Hardware)
- inputs: 4 tactile buttons (nets BTN_2..4 wired to the XMOS); encoder nets ENC_1..3 on the HAT; optional HiLink LD2410 / LD2450 mmWave over UART (GPIO43/44); LTR-303ALS light sensor; AHT20 temperature/humidity (I2C 0x38); headphone jack switch
- ports and extras: 2x Hirose FX23L-80P 80-pin expansion connectors; two USB-C (CORE/ESP and XMOS/SNDCARD)

## Confidence

high - HAT parts from the rev6.1 KiCad PDF text layer; I2S roles/rates from ESPHome and XMOS sources. Unverified: exact ESP32-S3 module part on the Core (core PDFs have no text layer; N16R8 from press and ESPHome 16 MB/octal PSRAM), LED count (docs: 24), speaker (user-supplied), current price.
