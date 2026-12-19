# Seeed ReSpeaker Lite (XU316) + XIAO ESP32-S3

ESP32-S3 board without a display; audio: TLV320AIC3204. 2 variants below.

`respeaker-lite` (the kit with the XIAO ESP32-S3): parts on pins and wiring in [mod.rs](mod.rs),
the description and looks in [device.toml](device.toml). The Koala Satellite is not emulated.

Emulated: formatBCE's ESPHome 2026.12.5 resets the XU316, reads its version (1.1.0: no update)
and its microphone mute over I2C, configures the TLV320AIC3204 and finishes its setup. Its
loop enables BLE for Improv on the S3's own controller and advertises it. The XU316 is modelled at its
interface (`chips::dsp::xu316`): its DSP is a pass-through (a guess).

## Common to all variants

- Display: none
- Audio: TLV320AIC3204; mics: 2 x PDM; duplex full, echo reference dsp

## Variants

### ReSpeaker Lite kit (XIAO ESP32-S3)

- SoC: ESP32-S3R8, in Seeed XIAO ESP32-S3, 2 cores at 240 MHz; 8 MB flash, 8 MB octal PSRAM

### Koala Satellite (formatBCE case + LED ring + dial on ReSpeaker Lite)

- SoC: ESP32-S3, in ESP32-S3-DevKitC-1 N16R8 (as used in the build guide; any 16 MB board), 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM

## Parts

| Function | Part | Bus | Only on |
| --- | --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |  |
| codec | [TLV320AIC3204](../../../../crates/chips/src/audio/tlv320aic3204) | I2C + I2S |  |
| mic | [PDM mic (part not named)](../../../../crates/chips/src/audio/pdm_mic) | PDM |  |
| dsp | [XU316](../../../../crates/chips/src/dsp/xu316) | I2S + I2C/SPI |  |

Other parts: SPI flash (Winbond in photo; firmware 1.0.8 adds ZB25VQ32D support) (XMOS flash); WS2812B-2020 (one RGB LED (XIAO D0 or XMOS)); WS2812B strip, 43 LEDs (144/m) (LED ring (GPIO13)); KY-040 (rotary encoder module)

## Links

- product: https://www.seeedstudio.com/ReSpeaker-Lite-p-5928.html
- wiki: https://wiki.seeedstudio.com/reSpeaker_usb_v3/
- wiki: https://github.com/formatBCE/Respeaker-ESPHome-integration/blob/main/readme/koala/README.md
- wiki: https://github.com/formatBCE/Respeaker-ESPHome-integration/blob/main/readme/koala/parts_and_tools.md
- schematic: https://files.seeedstudio.com/wiki/SenseCAP/respeaker/respeaker_lite_v1.0_sch_1.pdf
- pinout: https://github.com/respeaker/ReSpeaker_Lite/blob/master/doc/images/pinout.png
- pinout: https://github.com/formatBCE/Respeaker-ESPHome-integration/blob/main/readme/koala/images/respeaker-esp-pinout.jpg
- firmware: [Seeed XMOS firmwares (I2S/USB)](https://github.com/respeaker/ReSpeaker_Lite/tree/master/xmos_firmwares)
- firmware: [formatBCE ESPHome integration (Seeed-endorsed)](https://github.com/formatBCE/Respeaker-ESPHome-integration)
- firmware: [Seeed XIAO Arduino examples](https://github.com/respeaker/ReSpeaker_Lite/tree/master/xiao_esp32s3_arduino_examples)
- firmware: [Koala Satellite ESPHome (formatBCE)](https://github.com/formatBCE/Respeaker-ESPHome-integration/blob/main/config/koala-satellite.yaml)
- firmware: [Koala web installer](https://formatbce.github.io/Respeaker-ESPHome-integration/koala/)
- sources: [wiki.seeedstudio.com](https://wiki.seeedstudio.com/respeaker_lite_faq/), [respeaker/ReSpeaker_Lite](https://github.com/respeaker/ReSpeaker_Lite), [Respeaker-ESPHome-integration: respeaker-lite/hardware.yaml](https://github.com/formatBCE/Respeaker-ESPHome-integration/blob/main/packages/respeaker-lite/hardware.yaml), [hackster.io](https://www.hackster.io/news/seeed-studio-s-respeaker-lite-and-voice-assistant-kit-offer-low-power-on-device-voice-control-25ff3cb53cd5), [wiki.seeedstudio.com](https://wiki.seeedstudio.com/xiao_esp32s3_getting_started/) (+2 more in the research)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- ReSpeaker Lite kit (XIAO ESP32-S3): inputs: USR button (D2/GPIO3 in formatBCE); Mute button (XMOS; state read over I2C, GPIO4 toggle); XIAO BOOT/RST; 3.5 mm jack detect (mutes JST speaker)
- ReSpeaker Lite kit (XIAO ESP32-S3): ports and extras: XMOS USB-C port: USB Audio Class 2.0 with USB firmware, DFU
- Koala Satellite (formatBCE case + LED ring + dial on ReSpeaker Lite): inputs: ReSpeaker USR/Mute buttons bridged to D2/D3; user button GPIO42; KY-040 rotary encoder (GPIO47 CLK, GPIO21 DT, GPIO20 SW); 3.5 mm jack detect
- Koala Satellite (formatBCE case + LED ring + dial on ReSpeaker Lite): ports and extras: XMOS USB-C port: USB Audio Class 2.0 with USB firmware, DFU

## Confidence

ReSpeaker Lite kit (XIAO ESP32-S3): medium - Only the XIAO page of the schematic is published. Unknown: mic part and maker (Seeed says 2 digital mics, XU316 PDM input), amplifier part, speaker impedance, XMOS-to-DAC routing (inferred from Voice PE net names). PDM type follows from the XU316 mic input but is not stated by Seeed.; Koala Satellite (formatBCE case + LED ring + dial on ReSpeaker Lite): medium - Build-guide parts are recommendations; ESP32-S3 board is any DevKitC N16R8 clone (PSRAM/flash follow N16R8). ReSpeaker Lite unknowns as in the kit variant (mic part, amp part).

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 0 with a golden recorded from the emulator; they reached 3 of 3 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 2 guesses marked in the code.
