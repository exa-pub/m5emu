# Guition JC4880P443 (4.3" ESP32-P4)

ESP32-P4 board with a 4.3" 480x800 IPS LCD (ST7701S, MIPI-DSI) display; audio: ES8311 + NS4150.

Research records: `guition-jc4880p443` (fit partial). Not emulated yet.

## Summary

- SoC: ESP32-P4 (+ ESP32-C6 in the same module), in Guition JC-ESP32P4-M3 (-C6), 2 cores at 400 MHz; 16 MB flash, 32 MB hex (in-package) PSRAM
- Display: 4.3" 480x800 IPS LCD (ST7701S, MIPI-DSI); touch GT911 (Goodix), I2C 0x5D
- Audio: ES8311 + NS4150; mics: 1 x MSM381A3729H9CP; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-P4](../../../../crates/chips/src/soc/esp32_p4) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| mic | [MSM381A3729H9BPC](../../../../crates/chips/src/audio/msm381a3729h9bpc) | analog |
| display | [ST7701S](../../../../crates/chips/src/display/st7701s) | MIPI-DSI |
| touch | [GT911](../../../../crates/chips/src/touch/gt911) | I2C |
| power | [IP5306](../../../../crates/chips/src/power/ip5306) | I2C or none |

Other parts: NS4150 (class-D amp); MAX485 (RS-485)

## Links

- product: https://www.cnx-software.com/2025/08/12/4-3-inch-touch-display-board-features-single-esp32-p4-esp32-c6-module-supports-camera-and-speakers/
- schematic: https://github.com/ultramcu/guition-jc4880p443c-i-w/tree/master/schematic
- pinout: https://github.com/ultramcu/guition-jc4880p443c-i-w/blob/master/README.md
- firmware: [Guition vendor package JC4880P443C_I_W (~385 MB)](https://pan.jczn1688.com/directlink/1/HMI%20display/JC4880P443C_I_W.zip)
- firmware: [ESPHome mipi_dsi model JC4880P443](https://github.com/esphome/esphome/blob/dev/esphome/components/mipi_dsi/models/guition.py)
- firmware: [RealDeco xiaozhi-esphome hardware pack (under development)](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Under_Development/Modular/HW/guition_4.3_hw.yaml)
- firmware: [jtenniswood esphome-media-player device](https://github.com/jtenniswood/esphome-media-player/tree/main/devices/guition-esp32-p4-jc4880p443)
- sources: [github.com](https://github.com/ultramcu/guition-jc4880p443c-i-w (README + schematic sheets extracted from the vendor zip; saved ai.tmp/devices/details/src/group-3/guition-jc4880p443/)), [esphome-media-player: device/device.yaml](https://github.com/jtenniswood/esphome-media-player/blob/main/devices/guition-esp32-p4-jc4880p443/device/device.yaml)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- inputs: BOOT button GPIO35; capacitive touch; reset/power jumpers
- battery: Li-ion connector

## Confidence

medium - Schematic sheets (codec, mic, amp, power) come from the vendor zip via a community repo; I viewed sheets 01, 02, 05. CNX names it JC4880P433 (naming conflict). Chip rev v1.3 on tested units is an engineering sample per ultramcu. Amp watts, speaker spec, panel maker unknown; ST7701S maker from part-family knowledge.
