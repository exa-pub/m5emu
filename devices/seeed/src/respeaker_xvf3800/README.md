# Seeed reSpeaker XVF3800 4-Mic Array + XIAO ESP32-S3 (incl. reSpeaker Flex)

A round four-microphone array with an XMOS XVF3800 voice processor, a ring of 12 LEDs and a
TLV320AIC3104 codec, driven by a XIAO ESP32-S3 over I2S and I2C; no display. The reSpeaker Flex
Circular (48 kHz profile) is split into several boards.

Emulated as `--device respeaker-xvf3800` ([mod.rs](mod.rs), [device.toml](device.toml)): the
XIAO ESP32-S3 with the XVF3800 as a stub (its I2C control port at 0x2C and its I2S link, the
microphones through and the playback out) and the XIAO's BOOT key and LED. Firmware:
[firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-S3R8, in Seeed XIAO ESP32-S3, 2 cores at 240 MHz; 8 MB flash, 8 MB octal PSRAM
- Display: none
- Audio: TLV320AIC3104; mics: 4 x PDM; duplex full, echo reference dsp

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [TLV320AIC3104](../../../../crates/chips/src/audio/tlv320aic3104) | I2C + I2S |
| mic | [PDM mic (part not named)](../../../../crates/chips/src/audio/pdm_mic) | PDM |
| dsp | [XVF3800](../../../../crates/chips/src/dsp/xvf3800) | I2S + I2C |

Other parts: WS2812 x12 (LED ring driven by the XVF3800, power on X0D33); a speaker amp (part not
named, enable X0D31, active low)

## Links

- wiki: https://wiki.seeedstudio.com/respeaker_xvf3800_xiao_getting_started/
- wiki: https://wiki.seeedstudio.com/respeaker_xvf3800_xiao_i2s/
- wiki: https://wiki.seeedstudio.com/respeaker_flex_xiao_introduction/
- datasheet: https://www.xmos.com/documentation/XM-014888-PC/pdf/xvf3800_user_guide_v3.2.1.pdf
- sources: [Seeed ESPHome Assistant](https://github.com/respeaker/reSpeaker_XVF3800_ESPHome_Assistant),
  [XMOS firmwares](https://github.com/respeaker/reSpeaker_XVF3800_USB_4MIC_ARRAY/tree/master/xmos_firmwares),
  [xiaozhi board](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/seeed/xiao-esp32s3-respeaker-xvf3800),
  [formatBCE ESPHome integration](https://github.com/formatBCE/Respeaker-ESPHome-integration),
  [hackster.io](https://www.hackster.io/news/seeed-studio-taps-xmos-xvf3800-for-a-new-ai-powered-respeaker-microphone-array-512d822b3962),
  [cnx-software](https://www.cnx-software.com/2025/07/29/respeaker-xmos-xvf3800-4-mic-array-board-features-esp32-s3-module-works-over-usb/)

## Looks

- 4 PDM mics on a 66 mm square (an estimate from the AEC geometry, +-0.033 m), ring of 12 WS2812,
  red mute LED; USB-C (the XVF3800's: UAC 2.0, DFU), 3.5 mm jack, JST speaker
- [2D drawing](https://files.seeedstudio.com/wiki/respeaker_xvf3800_usb/respeaker_xvf3800_2d_mechanical_drawing.pdf),
  [STEP with XIAO](https://files.seeedstudio.com/wiki/respeaker_xvf3800_usb/3d/respeaker_mic_array_xvf3800_1_with-xiao-0820.stp),
  case [top](https://files.seeedstudio.com/wiki/respeaker_xvf3800_usb/3d/1-up.stp) / [bottom](https://files.seeedstudio.com/wiki/respeaker_xvf3800_usb/3d/1-down.stp)
- inputs: mute key (XMOS X1D09, handled in the DSP); reset; XIAO BOOT (GPIO 0)

## Known discrepancies

- Not modelled: the XVF3800's processing (the XMOS is a passthrough), its LED ring and mute key,
  and the codec and amplifier behind it.
- The control framing is assumed to be the XU316's.
- The 48 kHz build (the XMOS the I2S master) is not run.
- No schematic is published: the mic part, the amplifier part and the speaker's impedance are
  unknown; that the XVF3800 feeds the DAC comes from XMOS's generic INT-Device description.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 2 with console checks, 0 with a golden (recorded here); they reached 1 of 3 modelled parts, not pdm_mic, tlv320aic3104 ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
