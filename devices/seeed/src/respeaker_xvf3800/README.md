# Seeed reSpeaker XVF3800 4-Mic Array + XIAO ESP32-S3 (incl. reSpeaker Flex)

ESP32-S3 board without a display; audio: TLV320AIC3104.

Research records: `seeed-xiao-esp32s3-respeaker-xvf3800` (fit ideal). Emulated as `--device respeaker-xvf3800` ([mod.rs](mod.rs), [device.toml](device.toml)): the
XIAO ESP32-S3 with the XVF3800 as a stub (its I2C control port at 0x2C and its I2S link, the
microphones through and the playback out) and the XIAO's BOOT key and LED. Proven with xiaozhi
v2.6.0 (its default build, the ESP32 the I2S master at 16 kHz): it finds the XVF3800, starts its
Wi-Fi setup access point, and BOOT starts the audio test.

Known discrepancies: the XVF3800's processing, its LED ring and mute key, and the codec and
amplifier behind it are not modelled (the XMOS is a passthrough); the control framing is
assumed to be the XU316's; the 48 kHz build (the XMOS the I2S master) is not run.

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

Other parts: WS2812 x12 (LED ring driven by the XVF3800 (power on X0D33)); amplifier (enable X0D31, active low) (speaker amp, part not named)

## Links

- wiki: https://wiki.seeedstudio.com/respeaker_xvf3800_xiao_getting_started/
- wiki: https://wiki.seeedstudio.com/respeaker_xvf3800_xiao_i2s/
- wiki: https://wiki.seeedstudio.com/respeaker_flex_xiao_introduction/
- datasheet: https://www.xmos.com/documentation/XM-014888-PC/pdf/xvf3800_user_guide_v3.2.1.pdf
- firmware: [Seeed XVF3800 ESPHome Assistant](https://github.com/respeaker/reSpeaker_XVF3800_ESPHome_Assistant)
- firmware: [Seeed XVF3800 XMOS firmwares](https://github.com/respeaker/reSpeaker_XVF3800_USB_4MIC_ARRAY/tree/master/xmos_firmwares)
- firmware: [xiaozhi seeed/xiao-esp32s3-respeaker-xvf3800](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/seeed/xiao-esp32s3-respeaker-xvf3800)
- firmware: [formatBCE ESPHome integration (xvf3800 packages)](https://github.com/formatBCE/Respeaker-ESPHome-integration)
- sources: [respeaker/reSpeaker_XVF3800_USB_4MIC_ARRAY](https://github.com/respeaker/reSpeaker_XVF3800_USB_4MIC_ARRAY), [reSpeaker_XVF3800_ESPHome_Assistant: respeaker_xvf3800_assistant.yaml](https://github.com/respeaker/reSpeaker_XVF3800_ESPHome_Assistant/blob/master/respeaker_xvf3800_assistant.yaml), [hackster.io](https://www.hackster.io/news/seeed-studio-taps-xmos-xvf3800-for-a-new-ai-powered-respeaker-microphone-array-512d822b3962), [cnx-software.com](https://www.cnx-software.com/2025/07/29/respeaker-xmos-xvf3800-4-mic-array-board-features-esp32-s3-module-works-over-usb/)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- 4 PDM mics on a 66 mm square (estimate from the AEC geometry, +-0.033 m), ring of 12 WS2812, red mute LED; USB-C, 3.5 mm jack, JST speaker
- [2D drawing](https://files.seeedstudio.com/wiki/respeaker_xvf3800_usb/respeaker_xvf3800_2d_mechanical_drawing.pdf), [STEP with XIAO](https://files.seeedstudio.com/wiki/respeaker_xvf3800_usb/3d/respeaker_mic_array_xvf3800_1_with-xiao-0820.stp), case [top](https://files.seeedstudio.com/wiki/respeaker_xvf3800_usb/3d/1-up.stp) / [bottom](https://files.seeedstudio.com/wiki/respeaker_xvf3800_usb/3d/1-down.stp)
- inputs: mute button (XMOS X1D09; mute handled in the DSP); reset button; XIAO BOOT (GPIO0); DoA / beam direction over I2C
- ports and extras: XVF3800 USB-C (UAC 2.0 with USB firmware, DFU)

## Confidence

medium - No schematic published. Unknown: mic part/maker (Seeed: 4 PDM MEMS), amplifier part, speaker impedance. DAC fed by the XVF3800 is from the generic XMOS INT-Device description, not a board schematic. Census variant also covers the reSpeaker Flex Circular (48 kHz profile), whose hardware differs (split boards).

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 2 with console checks, 0 with a golden recorded from the emulator; they reached 1 of 3 modelled parts, not pdm_mic, tlv320aic3104 ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
