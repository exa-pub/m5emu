# Seeed ReSpeaker Lite (XU316) + XIAO ESP32-S3

ESP32-S3 voice board without a display: an XMOS XU316 DSP with two PDM microphones in front of a
TLV320AIC3204 codec. Two variants below.

Emulated as `--device respeaker-lite`, the kit with the XIAO ESP32-S3 ([mod.rs](mod.rs),
[device.toml](device.toml)), firmware in [firmware.toml](firmware.toml). The XU316 is modelled
at its interface (`chips::dsp::xu316`). The Koala Satellite is not emulated.

## Common to all variants

- Display: none
- Audio: TLV320AIC3204; mics: 2 x PDM; duplex full, echo reference dsp

## Variants

### ReSpeaker Lite kit (XIAO ESP32-S3)

- SoC: ESP32-S3R8, in Seeed XIAO ESP32-S3, 2 cores at 240 MHz; 8 MB flash, 8 MB octal PSRAM
- keys: USR (D2/GPIO 3 in formatBCE), Mute (XMOS; state read over I2C, GPIO 4 toggles), XIAO
  BOOT and RST; the 3.5 mm jack's detect mutes the JST speaker

### Koala Satellite (formatBCE case + LED ring + dial on ReSpeaker Lite)

- SoC: ESP32-S3, in ESP32-S3-DevKitC-1 N16R8 (as in the build guide; any 16 MB board), 2 cores
  at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- keys: the ReSpeaker's USR and Mute bridged to D2/D3; user key GPIO 42; KY-040 rotary encoder
  (GPIO 47 CLK, GPIO 21 DT, GPIO 20 SW); the build guide's parts are recommendations

## Parts

| Function | Part | Bus | Only on |
| --- | --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |  |
| codec | [TLV320AIC3204](../../../../crates/chips/src/audio/tlv320aic3204) | I2C + I2S |  |
| mic | [PDM mic (part not named)](../../../../crates/chips/src/audio/pdm_mic) | PDM |  |
| dsp | [XU316](../../../../crates/chips/src/dsp/xu316) | I2S + I2C/SPI |  |

Other parts: XMOS SPI flash (Winbond in the photo; firmware 1.0.8 adds ZB25VQ32D support); one
WS2812B-2020 (XIAO D0 or XMOS); on the Koala a WS2812B strip of 43 LEDs (144/m, GPIO 13) and a
KY-040 rotary encoder. The XMOS USB-C port is USB Audio Class 2.0 with the USB firmware, and DFU.

## Links

- product: https://www.seeedstudio.com/ReSpeaker-Lite-p-5928.html
- wiki: https://wiki.seeedstudio.com/reSpeaker_usb_v3/, [FAQ](https://wiki.seeedstudio.com/respeaker_lite_faq/),
  [XIAO ESP32-S3](https://wiki.seeedstudio.com/xiao_esp32s3_getting_started/)
- schematic (the XIAO page only): https://files.seeedstudio.com/wiki/SenseCAP/respeaker/respeaker_lite_v1.0_sch_1.pdf
- [respeaker/ReSpeaker_Lite](https://github.com/respeaker/ReSpeaker_Lite):
  [pinout](https://github.com/respeaker/ReSpeaker_Lite/blob/master/doc/images/pinout.png),
  [XMOS firmwares (I2S/USB)](https://github.com/respeaker/ReSpeaker_Lite/tree/master/xmos_firmwares),
  [XIAO Arduino examples](https://github.com/respeaker/ReSpeaker_Lite/tree/master/xiao_esp32s3_arduino_examples)
- [formatBCE ESPHome integration](https://github.com/formatBCE/Respeaker-ESPHome-integration)
  (Seeed-endorsed): [hardware.yaml](https://github.com/formatBCE/Respeaker-ESPHome-integration/blob/main/packages/respeaker-lite/hardware.yaml),
  Koala [README](https://github.com/formatBCE/Respeaker-ESPHome-integration/blob/main/readme/koala/README.md),
  [parts](https://github.com/formatBCE/Respeaker-ESPHome-integration/blob/main/readme/koala/parts_and_tools.md),
  [pinout](https://github.com/formatBCE/Respeaker-ESPHome-integration/blob/main/readme/koala/images/respeaker-esp-pinout.jpg),
  [YAML](https://github.com/formatBCE/Respeaker-ESPHome-integration/blob/main/config/koala-satellite.yaml),
  [web installer](https://formatbce.github.io/Respeaker-ESPHome-integration/koala/)
- [hackster.io](https://www.hackster.io/news/seeed-studio-s-respeaker-lite-and-voice-assistant-kit-offer-low-power-on-device-voice-control-25ff3cb53cd5)

## Known discrepancies

- The XU316's DSP is a pass-through (a guess).
- Unknown: the mics' part and maker (Seeed says two digital mics; PDM follows from the XU316's
  mic input but is not stated), the amplifier, the speaker's impedance, the XMOS-to-DAC routing
  (inferred from the Voice PE's net names).

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 0 with a golden (recorded here); they reached 3 of 3 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 2 guesses marked in the code.
