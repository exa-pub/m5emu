# FutureProofHomes Satellite1 (Core board + HAT)

ESP32-S3 board without a display; audio: PCM5122 + TAS2780.

Research records: `futureproofhomes-satellite1` (fit ideal). Emulated as `--device satellite1`
([mod.rs](mod.rs), [device.toml](device.toml)): the XU316 controlled over SPI as the Satellite1
XMOS firmware is (status frames, version, flash serial, GPIO ports with the Up/Down keys and the
mute switch; [xu316](../../../../crates/chips/src/dsp/xu316)), driving the I2S clocks; the
PCM5122, TAS2780, AHT20, LTR-303ALS, the 24-LED ring, the Action key and the status LED. Proven
with Satellite1-ESPHome v0.2.2-beta.2: it finds the XMOS at the version it embeds (v1.1.0), so it
does not reflash it, runs wake-word detection and offers Improv over BLE. Pins from its configs
(`core_board.yaml`, `satellite1.base.yaml`, `speaker.yaml`, `voice_assistant.yaml`).

Known discrepancies: the XMOS's DSP and its flash are not modelled (an image embedding another
XMOS version would erase and rewrite it over SPI); the FUSB302B does not answer; the TAS2780's
SAR supply readings are not modelled, so the firmware returns it to shutdown; the body is drawn
as an 80 mm disc (no dimensions published), keys placed by guess.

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

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 0 with a golden recorded from the emulator; they reached 5 of 5 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
