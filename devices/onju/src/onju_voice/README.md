# Onju Voice (Nest Mini drop-in PCB)

ESP32-S3 drop-in PCB for the Google Nest Mini (2nd gen) without a display: a MAX98357A amplifier,
two SPH0645 microphones, six RGB LEDs and touch pads.

Emulated as `--device onju-voice` ([mod.rs](mod.rs), [device.toml](device.toml)): the MAX98357A
(SD_MODE on GPIO 21), the SPH0645 microphones on the shared I2S bus, the six SK6812 and the mute
slide switch. Parts from the schematic PDF's text layer and ESPHome's pins. The firmware is
published as source only; the `build` entry in [firmware.toml](firmware.toml) builds tetele's
satellite configuration with `scripts/esphome/build.sh`.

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

Other parts: W25Q128JVSIQ (16 MB flash); SK6812MINI-E x4 + SK6812D-EC3210R x2 (GPIO 11)

## Links

- product: https://www.pcbway.com/project/shareproject/Onju_Voice_d33625a1.html
- schematic: https://github.com/justLV/onju-voice/blob/master/images/Schematic.pdf
- [justLV onju-voice](https://github.com/justLV/onju-voice) (Arduino firmware and server)
- [tetele onju-voice-satellite](https://github.com/tetele/onju-voice-satellite) (ESPHome) and its
  [microWakeWord YAML](https://github.com/tetele/onju-voice-satellite/blob/main/esphome/onju-voice-microwakeword.yaml)

## Looks

- no case of its own: it goes into the Nest Mini's shell, 98 mm across and 42 mm high (Google's
  spec), and reuses its speaker, touch panels, mute switch and fabric top; the LEDs show through
  the fabric; no mechanical files published ([repo](https://github.com/justLV/onju-voice))
- inputs: 3 capacitive touch pads (GPIO 2/3/4: centre, left, right); the Nest Mini's mute slide
  switch
- ports: USB and a debug ribbon for programming

## Known discrepancies

- The touch pads are not modelled (the ESP32-S3's touch sensor has no model).
- The mute switch's levels are what the configuration's reading implies.
- The second microphone hears what the first does.
- Unverified: the speaker (the Nest Mini's; impedance and power not documented), the MAX98357A's
  gain setting.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 0 with a golden (recorded here); they reached 0 of 2 modelled parts, not max98357a, sph0645lm4h_b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
