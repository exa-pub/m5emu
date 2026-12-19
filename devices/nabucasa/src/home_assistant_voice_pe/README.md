# Home Assistant Voice Preview Edition

ESP32-S3 voice assistant without a display: an XMOS XU316 DSP with two PDM microphones in front
of a TLV320AIC3204 codec and a TPA6211A1 amplifier; an LED ring around a rotary dial.

Emulated as `--device home-assistant-voice-pe` ([mod.rs](mod.rs), [device.toml](device.toml)),
firmware in [firmware.toml](firmware.toml). Parts and I2S topology are read from the published
KiCad schematic and PCB (CERN-OHL-P). The XU316 is modelled at its interface
(`chips::dsp::xu316`). BLE for Improv runs on the S3's own controller (ROM and ESP-IDF's library
on the link controller's model; no ELF needed).

## Summary

- SoC: ESP32-S3R8, 2 cores at 240 MHz; 16 MB flash, 8 MB octal (in-package) PSRAM
- Display: none
- Audio: TLV320AIC3204 + TPA6211A1; mics: 2 x MSM261DHP006; duplex full, echo reference dsp

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [TLV320AIC3204](../../../../crates/chips/src/audio/tlv320aic3204) | I2C + I2S |
| amp | [TPA6211A1](../../../../crates/chips/src/audio/tpa6211a1) | analog |
| mic | [MSM261DHP006](../../../../crates/chips/src/audio/msm261dhp006) | PDM |
| dsp | [XU316](../../../../crates/chips/src/dsp/xu316) | I2S + I2C/SPI |

Other parts:

- ZB25VQ32 (the XMOS's 4 MB boot flash); ZB25VQ128 / W25Q256JV (alternative footprints of the S3's
  flash; the firmware uses 16 MB)
- WS2812B-2020 x12 (LED ring, GPIO 21)
- SN74LVC125A, SN74LVC1G17 (mic clock and data buffer, signal buffers)
- SGM7222 (USB 2.0 switch: ESP or XMOS on the USB-C port)
- ST-PJ-930A (3.5 mm stereo jack with detect); TXS0102 (level shifter of the Grove I2C port)

## Links

- product: https://www.home-assistant.io/voice-pe/
- schematic: https://github.com/esphome/home-assistant-voice-pe/blob/dev/hardware/KiCad/Home%20Assistant%20Voice%20PE.pdf
- datasheet: https://www.ti.com/product/TLV320AIC3204
- [ESPHome firmware](https://github.com/esphome/home-assistant-voice-pe):
  [KiCad](https://github.com/esphome/home-assistant-voice-pe/tree/dev/hardware/KiCad),
  [home-assistant-voice.yaml](https://github.com/esphome/home-assistant-voice-pe/blob/dev/home-assistant-voice.yaml),
  [home-assistant-voice.8mb.yaml](https://github.com/esphome/home-assistant-voice-pe/blob/dev/home-assistant-voice.8mb.yaml)
- [XU316 firmware (voice-kit-xmos-firmware)](https://github.com/esphome/voice-kit-xmos-firmware):
  [ffva_int.cmake](https://github.com/esphome/voice-kit-xmos-firmware/blob/dev/src/ffva/ffva_int.cmake),
  [app_conf.h](https://github.com/esphome/voice-kit-xmos-firmware/blob/dev/src/ffva/src/app_conf.h)
- [web installer](https://firmware.nabucasa.com/install/voice-pe/)

## Looks

- 84 x 84 x 21 mm, 96 g; white and semi-transparent; LED ring around a rotary dial with the
  centre button ([product](https://www.home-assistant.io/voice-pe/))
- mute switch on the side (cuts the mics' power in hardware); USB-C (5 V 2 A) and 3.5 mm out on
  the back; Grove port on the bottom; U.FL footprint and chip antenna
- inputs: centre button (GPIO 0); rotary dial (GPIO 16, GPIO 18); the jack's detect

## Known discrepancies

- The XU316's DSP is a pass-through (a guess).
- The S3's BLE controller does not take connections, so an Improv connection is not made.
- Unverified: the speaker's impedance and power, the amplifier's output power at the fitted
  speaker, which flash footprint is populated (the firmware says 16 MB; an 8 MB build exists for
  other boards).

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 0 with a golden (recorded here); they reached 3 of 4 modelled parts, not tpa6211a1 ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 1 guess marked in the code.
