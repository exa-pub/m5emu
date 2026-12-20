# Guition JC4880P443 (4.3" ESP32-P4)

ESP32-P4 board with a 4.3" 480x800 IPS LCD (ST7701S, MIPI-DSI) and GT911 touch; audio: ES8311 +
NS4150; a camera on MIPI-CSI; Wi-Fi through the ESP32-C6 in the same module. CNX names it
JC4880P433.

Emulated as `--device jc4880p443` ([mod.rs](mod.rs), [device.toml](device.toml)): the ST7701S
on MIPI-DSI, the GT911, the ES8311 with the NS4150 (enable on GPIO 11), the backlight on GPIO 23,
the C6 on SDIO running Guition's ESP-Hosted slave, and the OV02C10 on MIPI-CSI (one lane, SCCB
0x36 on the touch bus, no reset or power-down line: the factory demo's
[sdkconfig](https://github.com/guitionofficial/P4-series/blob/c2dfeca968a0dc30fbb50c05a740cc91c1d3c43c/JC4880P443C_I_W/JC4880P443C_I_W/1-Demo/idf_examples/ESP-IDF_5.5.4/esp_brookesia_phone/sdkconfig#L779-L785)
and its [ov02c10 driver](https://github.com/guitionofficial/P4-series/tree/c2dfeca968a0dc30fbb50c05a740cc91c1d3c43c/JC4880P443C_I_W/JC4880P443C_I_W/1-Demo/idf_examples/ESP-IDF_5.5.4/esp_brookesia_phone/components/esp_cam_sensor/sensors/ov02c10)).
Guition's images are inside the board's package (`JC4880P443C_I_W.zip`, behind a
shard-downloading page), which `scripts/guition/fetch.sh` fetches and unpacks (the `build`
entries in [firmware.toml](firmware.toml)).

## Summary

- SoC: ESP32-P4 (+ ESP32-C6 in the same module), in Guition JC-ESP32P4-M3 (-C6), 2 cores at
  400 MHz; 16 MB flash, 32 MB hex (in-package) PSRAM; tested units carry chip revision v1.3, an
  engineering sample per ultramcu
- Display: 4.3" 480x800 IPS LCD (ST7701S, MIPI-DSI); touch GT911 (Goodix), I2C 0x5D
- Audio: ES8311 + NS4150; mics: 1 x MSM381A3729H9CP; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-P4](../../../../crates/soc/esp32p4) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| mic | [MSM381A3729H9BPC](../../../../crates/chips/src/audio/msm381a3729h9bpc) | analog |
| display | [ST7701S](../../../../crates/chips/src/display/st7701s) | MIPI-DSI |
| touch | [GT911](../../../../crates/chips/src/touch/gt911) | I2C |
| camera | [OV02C10](../../../../crates/chips/src/camera/ov02c10) | MIPI-CSI (1 lane) + SCCB 0x36 |
| power | [IP5306](../../../../crates/chips/src/power/ip5306) | I2C or none |

Other parts: MAX485 (RS-485)

## Links

- product: https://www.cnx-software.com/2025/08/12/4-3-inch-touch-display-board-features-single-esp32-p4-esp32-c6-module-supports-camera-and-speakers/
- [ultramcu/guition-jc4880p443c-i-w](https://github.com/ultramcu/guition-jc4880p443c-i-w):
  [schematic](https://github.com/ultramcu/guition-jc4880p443c-i-w/tree/master/schematic) (sheets
  from the vendor package), [pinout](https://github.com/ultramcu/guition-jc4880p443c-i-w/blob/master/README.md)
- [Guition package JC4880P443C_I_W](https://pan.jczn1688.com/directlink/1/HMI%20display/JC4880P443C_I_W.zip)
  (~385 MB)
- ESPHome: [mipi_dsi model JC4880P443](https://github.com/esphome/esphome/blob/dev/esphome/components/mipi_dsi/models/guition.py),
  [RealDeco hardware pack (in development)](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Under_Development/Modular/HW/guition_4.3_hw.yaml),
  [jtenniswood esphome-media-player](https://github.com/jtenniswood/esphome-media-player/tree/main/devices/guition-esp32-p4-jc4880p443)
  and its [device.yaml](https://github.com/jtenniswood/esphome-media-player/blob/main/devices/guition-esp32-p4-jc4880p443/device/device.yaml)

## Looks

- inputs: BOOT (GPIO 35), the touch screen; reset and power jumpers
- battery: Li-ion connector

## Known discrepancies

- xiaozhi goes no further than its starting screen: the ESP-Hosted link to the C6 does not come
  up (not investigated).
- That every board carries the OV02C10 is a guess (the factory demo expects it, no schematic
  sheet at hand shows the connector).
- The GT911's interrupt line, the RS-485 port and the charger are not modelled.
- The board's size is an estimate.
- Unknown: the amplifier's power, the speaker, the panel's maker; Sitronix as the ST7701S's maker
  is from the part family.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 2 with console checks, 2 with a golden (recorded here); they reached 5 of 7 modelled parts, not ip5306, ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
