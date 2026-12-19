# Guition JC4880P443 (4.3" ESP32-P4)

ESP32-P4 board with a 4.3" 480x800 IPS LCD (ST7701S, MIPI-DSI) display; audio: ES8311 + NS4150.

Research records: `guition-jc4880p443` (fit partial). Emulated as `--device jc4880p443` ([mod.rs](mod.rs), [device.toml](device.toml)): the
ST7701S 4.3" glass on MIPI-DSI, the GT911, the ES8311 with the NS4150 (enable on GPIO 11), the
backlight on GPIO 23, the module's ESP32-C6 on SDIO running Guition's ESP-Hosted slave as the
co-processor, and the [OV02C10](../../../../crates/chips/src/camera/ov02c10) camera on MIPI-CSI (one
lane, SCCB 0x36 on the touch bus, no reset or power-down line: the factory demo's
[sdkconfig](https://github.com/guitionofficial/P4-series/blob/c2dfeca968a0dc30fbb50c05a740cc91c1d3c43c/JC4880P443C_I_W/JC4880P443C_I_W/1-Demo/idf_examples/ESP-IDF_5.5.4/esp_brookesia_phone/sdkconfig#L779-L785)
and its [ov02c10 driver](https://github.com/guitionofficial/P4-series/tree/c2dfeca968a0dc30fbb50c05a740cc91c1d3c43c/JC4880P443C_I_W/JC4880P443C_I_W/1-Demo/idf_examples/ESP-IDF_5.5.4/esp_brookesia_phone/components/esp_cam_sensor/sensors/ov02c10)).
Guition's images are inside the board's package (`JC4880P443C_I_W.zip`, behind a
shard-downloading page), which `scripts/guition/fetch.sh` fetches and unpacks (the `build` entries
in [firmware.toml](firmware.toml)). Proven with the package's xiaozhi 2.0.4: the panel is brought
up (its ID read back) and the starting screen shows; and with the factory demo V2.2: its launcher,
and its Camera app streaming the test card from the OV02C10.

Known discrepancies: xiaozhi goes no further than its starting screen: the ESP-Hosted link to the
C6 does not come up (not investigated); that every board carries the OV02C10 is a guess (the
factory demo expects it, no schematic sheet at hand shows the connector); the GT911's interrupt
line, the RS-485 port and the charger are not modelled; the board's size is an estimate.

## Summary

- SoC: ESP32-P4 (+ ESP32-C6 in the same module), in Guition JC-ESP32P4-M3 (-C6), 2 cores at 400 MHz; 16 MB flash, 32 MB hex (in-package) PSRAM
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

Other parts: NS4150 (class-D amp); MAX485 (RS-485)

## Links

- product: https://www.cnx-software.com/2025/08/12/4-3-inch-touch-display-board-features-single-esp32-p4-esp32-c6-module-supports-camera-and-speakers/
- schematic: https://github.com/ultramcu/guition-jc4880p443c-i-w/tree/master/schematic
- pinout: https://github.com/ultramcu/guition-jc4880p443c-i-w/blob/master/README.md
- firmware: [Guition vendor package JC4880P443C_I_W (~385 MB)](https://pan.jczn1688.com/directlink/1/HMI%20display/JC4880P443C_I_W.zip)
- firmware: [ESPHome mipi_dsi model JC4880P443](https://github.com/esphome/esphome/blob/dev/esphome/components/mipi_dsi/models/guition.py)
- firmware: [RealDeco xiaozhi-esphome hardware pack (under development)](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Under_Development/Modular/HW/guition_4.3_hw.yaml)
- firmware: [jtenniswood esphome-media-player device](https://github.com/jtenniswood/esphome-media-player/tree/main/devices/guition-esp32-p4-jc4880p443)
- sources: [github.com](https://github.com/ultramcu/guition-jc4880p443c-i-w), [esphome-media-player: device/device.yaml](https://github.com/jtenniswood/esphome-media-player/blob/main/devices/guition-esp32-p4-jc4880p443/device/device.yaml)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- inputs: BOOT button GPIO35; capacitive touch; reset/power jumpers
- battery: Li-ion connector

## Confidence

medium - Schematic sheets (codec, mic, amp, power) come from the vendor zip via a community repo; I viewed sheets 01, 02, 05. CNX names it JC4880P433 (naming conflict). Chip rev v1.3 on tested units is an engineering sample per ultramcu. Amp watts, speaker spec, panel maker unknown; ST7701S maker from part-family knowledge.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 2 with console checks, 2 with a golden recorded from the emulator; they reached 5 of 7 modelled parts, not ip5306, ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
