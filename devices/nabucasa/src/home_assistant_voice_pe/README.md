# Home Assistant Voice Preview Edition

ESP32-S3 board without a display; audio: TLV320AIC3204 + TPA6211A1.

`home-assistant-voice-pe`: parts on pins and wiring in [mod.rs](mod.rs), the description and
looks in [device.toml](device.toml).

Emulated: ESPHome's Home Assistant Voice PE 26.11.0 resets the XU316, reads its firmware version
over I2C (1.3.1: no update), configures the TLV320AIC3204 and finishes its setup. Its loop
enables BLE for Improv on the S3's own controller (ROM and ESP-IDF's library on the link
controller's model; no ELF needed), advertises "ha-voice-pe-…" and waits for the centre button
to authorise; the LED ring animates. Not proven yet: the dial, the buttons and the sounds; an
Improv connection (the S3's controller does not connect yet). The XU316 is
modelled at its interface (`chips::dsp::xu316`): its DSP is a pass-through (a guess).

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

Other parts: ZB25VQ32 (XMOS boot flash (4 MB)); ZB25VQ128 / W25Q256JV (alternative footprints) (ESP32-S3 flash; firmware uses 16 MB); WS2812B-2020 x12 (LED ring (GPIO21)); SN74LVC125A, SN74LVC1G17 (mic clock/data buffer, signal buffers); SGM7222 (USB 2.0 switch (ESP or XMOS on the USB-C port)); ST-PJ-930A (3.5 mm stereo jack with detect)

## Links

- product: https://www.home-assistant.io/voice-pe/
- schematic: https://github.com/esphome/home-assistant-voice-pe/blob/dev/hardware/KiCad/Home%20Assistant%20Voice%20PE.pdf
- datasheet: https://www.ti.com/product/TLV320AIC3204
- firmware: [ESPHome Home Assistant Voice PE firmware](https://github.com/esphome/home-assistant-voice-pe)
- firmware: [XMOS XU316 firmware (voice-kit-xmos-firmware)](https://github.com/esphome/voice-kit-xmos-firmware)
- firmware: [Web installer](https://firmware.nabucasa.com/install/voice-pe/)
- sources: [home-assistant-voice-pe: hardware/KiCad](https://github.com/esphome/home-assistant-voice-pe/tree/dev/hardware/KiCad), [home-assistant-voice-pe: home-assistant-voice.yaml](https://github.com/esphome/home-assistant-voice-pe/blob/dev/home-assistant-voice.yaml), [home-assistant-voice-pe: home-assistant-voice.8mb.yaml](https://github.com/esphome/home-assistant-voice-pe/blob/dev/home-assistant-voice.8mb.yaml), [voice-kit-xmos-firmware: ffva/ffva_int.cmake](https://github.com/esphome/voice-kit-xmos-firmware/blob/dev/src/ffva/ffva_int.cmake), [voice-kit-xmos-firmware: src/app_conf.h](https://github.com/esphome/voice-kit-xmos-firmware/blob/dev/src/ffva/src/app_conf.h)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- 84 x 84 x 21 mm, 96 g; white and semi-transparent; LED ring around a rotary dial with the centre button ([product](https://www.home-assistant.io/voice-pe/))
- mute switch on the side; USB-C (5 V 2 A) and 3.5 mm out on the back; Grove port on the bottom
- inputs: center button (GPIO0); rotary dial / encoder (GPIO16, GPIO18); mic mute slide switch (cuts mic power in hardware); 3.5 mm jack detect
- ports and extras: U.FL footprint and chip antenna; Grove I2C port (TXS0102 level shifter)

## Confidence

high - Parts and I2S topology read from the published KiCad schematic and PCB (CERN-OHL-P). Unverified: speaker impedance/power, amplifier output power at the fitted speaker, which flash footprint is populated (firmware says 16 MB; an 8 MB build also exists for other boards).

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 0 with a golden recorded from the emulator; they reached 3 of 4 modelled parts, not tpa6211a1 ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 1 guess marked in the code.
