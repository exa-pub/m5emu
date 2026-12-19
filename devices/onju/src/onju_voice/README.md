# Onju Voice (Nest Mini drop-in PCB)

ESP32-S3 board without a display; audio: MAX98357A.

Research records: `onju-voice` (fit partial). Emulated as `--device onju-voice` ([mod.rs](mod.rs), [device.toml](device.toml)): the
MAX98357A (SD_MODE on GPIO 21), the SPH0645 microphones on the shared I2S bus, the six SK6812 and
the mute slide switch. Its firmware is published as source only; proven with ESPHome's build of
tetele's satellite configuration (`esphome/onju-voice.yaml` at a pinned commit,
`scripts/esphome/build.sh` with ESPHome 2024.12.4; the `build` entry in [firmware.toml](firmware.toml)):
it boots its LEDs, media player and voice assistant, and the mute switch disables its wake word.

Known discrepancies: the touch pads are not modelled (the ESP32-S3's touch sensor has no model);
the mute switch's levels are what the configuration's reading implies; the second microphone hears
what the first does.

## Summary

- SoC: ESP32-S3R8, 2 cores at 240 MHz; 16 MB flash, 8 MB octal (in-package) PSRAM
- Display: none
- Audio: MAX98357A; mics: 2 x SPH0645LM4H-B; duplex full, echo reference software-only

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| amp | [MAX98357A](../../../../crates/chips/src/audio/max98357a) | I2S |
| mic | [SPH0645LM4H-B](../../../../crates/chips/src/audio/sph0645lm4h_b) | I2S |

Other parts: W25Q128JVSIQ (16 MB flash); SK6812MINI-E x4 + SK6812D-EC3210R x2 (6 RGB LEDs (GPIO11))

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- product: https://www.pcbway.com/project/shareproject/Onju_Voice_d33625a1.html
- schematic: https://github.com/justLV/onju-voice/blob/master/images/Schematic.pdf
- firmware: [justLV onju-voice (Arduino firmware + server)](https://github.com/justLV/onju-voice)
- firmware: [tetele onju-voice-satellite (ESPHome, microWakeWord)](https://github.com/tetele/onju-voice-satellite)
- sources: [onju-voice-satellite: esphome/onju-voice-microwakeword.yaml](https://github.com/tetele/onju-voice-satellite/blob/main/esphome/onju-voice-microwakeword.yaml)

## Looks

- no own case: drop-in PCB for the Google Nest Mini (2nd gen) shell, 98 mm diameter x 42 mm (Google spec); reuses its speaker, touch panels, mute switch and fabric top; LEDs show through the fabric; no mechanical files published ([repo](https://github.com/justLV/onju-voice))
- inputs: 3 capacitive touch pads (ESP32-S3 touch on GPIO2/3/4: centre, left, right); original Nest Mini mute slide switch
- ports and extras: USB and debug ribbon for programming

## Confidence

high - Parts from the schematic PDF text layer and ESPHome pins. Unverified: speaker (reused Nest Mini part; impedance/power not documented), MAX98357A gain setting.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 0 with a golden recorded from the emulator; they reached 0 of 2 modelled parts, not max98357a, sph0645lm4h_b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
