# Guition JC3636K718C (round knob display)

ESP32-S3 board with a 1.8" 360x360 IPS LCD (ST77916, QSPI) display; audio: PCM5100A + NS4150B.

Research records: `guition-jc3636k718c` (fit poor). Not emulated yet.

## Summary

- SoC: ESP32-S3R8, 2 cores at 240 MHz; 16 MB flash, 8 MB octal (in package) PSRAM
- Display: 1.8" 360x360 IPS LCD (ST77916, QSPI); touch CST816 (Hynitron), I2C 0x15
- Audio: PCM5100A + NS4150B; mics: 1 x MSM261D4030H1CPM; duplex full, echo reference none

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/chips/src/soc/esp32_s3) |  |
| codec | [PCM5100A](../../../../crates/chips/src/audio/pcm5100a) | I2S |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| mic | [MSM261D4030H1CPM](../../../../crates/chips/src/audio/msm261d4030h1cpm) | PDM |
| display | [ST77916](../../../../crates/chips/src/display/st77916) | QSPI |
| touch | [CST816](../../../../crates/chips/src/touch/cst816) | I2C |
| power | [ETA6003](../../../../crates/chips/src/power/eta6003) | none |

Other parts: W25Q128JVPIQ (16 MB flash); DRV2605L (haptic driver, I2C 0x5A); WS2812E-1313 x12 (LED ring on GPIO0); microSD (TF-018) (4-bit SDMMC)

## Links

- pinout: https://github.com/M0LTE/esp32-knob/blob/main/docs/hardware.md
- pinout: https://github.com/leeyj/guition-jc3636k718-knob-firmware/blob/main/docs/hardware.md
- firmware: [MichalZaniewicz ESPHome HA voice assistant](https://github.com/MichalZaniewicz/esphome-guition-jc3636k718c-va)
- sources: [esphome-guition-jc3636k718c-va: comm/MichalZaniewicz_esphome-guition-jc3636k718c-va__base_core.yaml)](https://github.com/MichalZaniewicz/esphome-guition-jc3636k718c-va/blob/main/base/core.yaml (local copy raw/comm/MichalZaniewicz_esphome-guition-jc3636k718c-va__base_core.yaml)), [esp32-knob: guition-jc3636k718c/M0LTE-hardware.md)](https://github.com/M0LTE/esp32-knob/blob/main/docs/hardware.md (saved ai.tmp/devices/details/src/group-3/guition-jc3636k718c/M0LTE-hardware.md)), [guition-jc3636k718-knob-firmware: guition-jc3636k718c/leeyj-hardware.md)](https://github.com/leeyj/guition-jc3636k718-knob-firmware/blob/main/docs/hardware.md (saved ai.tmp/devices/details/src/group-3/guition-jc3636k718c/leeyj-hardware.md))
- runnable images: [firmware.toml](firmware.toml)

## Looks

- inputs: rotary knob (not quadrature: GPIO1 / GPIO2 each pulse per detent direction); capacitive touch; BOOT button on GPIO0 (shared with LED ring data); no knob push switch, no reset button; DRV2605L haptic (LRA)
- battery: Li-ion, 2-pin 1.25 mm; VCC_OUT/2 on GPIO6 (10k/10k); slide power switch

## Confidence

high - M0LTE checked every net against the manufacturer schematics (JC3636K718.pdf main board, JC3636K718_P.pdf base board) and hardware; I did not open the vendor PDFs myself. Mic maker, panel maker, amp watts, speaker spec and price unknown. Whether units ship with a speaker is doubtful (leeyj: none fitted).
