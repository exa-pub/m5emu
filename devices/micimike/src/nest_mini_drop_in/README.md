# MiciMike Nest Mini drop-in PCB

ESP32-S3 board without a display; audio: TAS5805M (mono PBTL).

Research records: `micimike-nest-mini-drop-in` (fit good). Not emulated: no firmware for the board exists to run. Its
README (rev 3, iMike78/nest-mini-drop-in-pcb at 17d3002e, 2026-12-08) says the design has not been
validated on hardware, that the ESP32-P4's audio firmware (the microphones reach the S3 only
through it) is still being written, and that the ESPHome configuration `MiciMike.yaml` targeted the
earlier revision with an XMOS XU316 — and that file is no longer in the repository. Nothing can be
built for the current board, so it waits for the maker's firmware (checked again 2026-12-19: no
commit and no release since 17d3002e).

## Summary

- SoC: ESP32-S3R8 (main) + ESP32-P4 (audio co-processor) + optional ESP32-C6FH8, 2 cores at 240 MHz; 16 MB flash, 8 MB octal (in-package, S3) PSRAM
- Display: none
- Audio: TAS5805M (mono PBTL); mics: 3 x T3902 (MMICT390200012); duplex full, echo reference dsp

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| amp | [TAS5805M](../../../../crates/chips/src/audio/tas5805m) | I2C + I2S |
| mic | [T3902](../../../../crates/chips/src/audio/t3902) | PDM |
| radio | [ESP32-C6 (co-processor)](../../../../crates/soc/esp32c6) | SDIO (ESP-Hosted) |
| touch | [MPR121](../../../../crates/chips/src/touch/mpr121) | I2C |

Other parts: ESP32-P4 + W25Q128 (audio processor with 16 MB flash); SK6805-EC20 x4 + SK6812D-EC3210R x2 (RGB LEDs via SN74AHCT1G125); W25Q128 (S3 flash 16 MB)

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- wiki: https://github.com/iMike78/nest-mini-drop-in-pcb/blob/main/README.md
- schematic: https://github.com/iMike78/nest-mini-drop-in-pcb/blob/main/nest-mini-v2-drop-in-pcb.kicad_sch
- firmware: [MiciMike repo (ESPHome MiciMike.yaml, targets an older revision)](https://github.com/iMike78/nest-mini-drop-in-pcb)

## Looks

- no own case: drop-in PCB for the Google Nest Mini (2nd gen) shell, 98 mm diameter x 42 mm (Google spec); KiCad PCB, part STEP models and a [3D render](https://github.com/iMike78/nest-mini-drop-in-pcb/releases/download/v0.9-test-batch/3D.png) in the [repo](https://github.com/iMike78/nest-mini-drop-in-pcb)
- inputs: MPR121 capacitive touch on the original touch surface; original mute slide switch (also cuts mic LDO in hardware)
- ports and extras: Full variant: ESP32-C6 802.15.4 Thread/Zigbee; Johanson 2450AT18A100E chip antennas

## Confidence

low - Design-stage hardware; facts are from the README of rev 3 (KiCad 10) and change between revisions. Unknown: P4 PSRAM, sample rates, actual AEC firmware. Census lists a single variant; rev 2 (XU316) differs.
