# Onju Voice (Nest Mini drop-in PCB)

ESP32-S3 board without a display; audio: MAX98357A.

Research records: `onju-voice` (fit partial). Not emulated: no image of firmware can be downloaded for it — the Onju Voice's firmware (justLV's Arduino sketch, tetele's ESPHome configuration) is published as source only.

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
