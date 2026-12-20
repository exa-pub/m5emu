# FutureProofHomes Satellite1 (Core board + HAT)

ESP32-S3 voice satellite for Home Assistant without a display: an XMOS XU316 audio processor
with four PDM microphones, a PCM5122 DAC and a TAS2780 amplifier, a 24-LED ring.

Emulated as `--device satellite1` ([mod.rs](mod.rs), [device.toml](device.toml)): the XU316
controlled over SPI as the Satellite1 XMOS firmware is (status frames, version, flash serial,
GPIO ports with the Up/Down keys and the mute switch; [xu316](../../../../crates/chips/src/dsp/xu316)),
driving the I2S clocks; the PCM5122, TAS2780, AHT20, LTR-303ALS, the LED ring, the Action key and
the status LED. Pins from the Satellite1-ESPHome configs (`core_board.yaml`,
`satellite1.base.yaml`, `speaker.yaml`, `voice_assistant.yaml`); I2S roles and rates from
ESPHome and XMOS sources. Firmware: [firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-S3 N16R8, 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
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

Other parts: W25Q64JV (XMOS flash, 8 MB); WS2812E-1313 (LED ring); LD2410 / LD2450 (optional
mmWave presence)

## Links

- product: https://futureproofhomes.net/
- wiki: https://docs.futureproofhomes.net/satellite1-introduction/
  ([source](https://github.com/FutureProofHomes/Documentation/blob/main/docs/satellite1-introduction.md),
  [FAQ](https://github.com/FutureProofHomes/Documentation/blob/main/docs/satellite1-faqs.md))
- hardware: https://github.com/FutureProofHomes/Satellite1-Hardware (STEP of core, HAT, shim and
  shoe boards)
- schematic: https://github.com/FutureProofHomes/Satellite1-Hardware/blob/main/hat/rev6.1hatSCH.pdf
- schematic: https://github.com/FutureProofHomes/Satellite1-Hardware/blob/main/core/rev5.1coreSCH.pdf
- firmware: [Satellite1-ESPHome](https://github.com/FutureProofHomes/Satellite1-ESPHome)
  ([config](https://github.com/FutureProofHomes/Satellite1-ESPHome/tree/develop/config)),
  [Satellite1-XMOS](https://github.com/FutureProofHomes/Satellite1-XMOS)
- [cnx-software article](https://www.cnx-software.com/2025/05/16/satellite1-dev-kit-is-an-home-assistant-compatible-diy-voice-assistant-with-esp32-s3-module-xmos-xu316-audio-processor/)

## Looks

- inputs: 4 tactile buttons (nets BTN_2..4 wired to the XMOS); encoder nets ENC_1..3 on the HAT;
  optional HiLink LD2410 / LD2450 mmWave over UART (GPIO 43/44); light sensor; AHT20 (I2C 0x38);
  headphone jack switch
- ports: 2x Hirose FX23L-80P 80-pin expansion connectors; two USB-C (CORE/ESP and XMOS/SNDCARD)

## Known discrepancies

- The XMOS's DSP and its flash are not modelled (an image embedding another XMOS version would
  erase and rewrite it over SPI).
- The FUSB302B does not answer.
- The TAS2780's SAR supply readings are not modelled, so the firmware returns it to shutdown.
- The body is drawn as an 80 mm disc (no dimensions published), keys placed by guess.
- Unverified: the exact ESP32-S3 module on the Core (its PDFs have no text layer; N16R8 from the
  press and ESPHome's 16 MB / octal PSRAM), the LED count (24 per the docs), the speaker
  (user-supplied).

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 0 with a golden (recorded here); they reached 5 of 5 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
