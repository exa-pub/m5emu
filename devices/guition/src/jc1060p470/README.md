# Guition JC1060P470 (7" ESP32-P4)

ESP32-P4 board with a 7.0" 1024x600 IPS LCD (JD9165, MIPI-DSI) display; audio: ES8311 + NS4150.

Research records: `guition-jc1060p470` (fit good). Emulated as `--device jc1060p470` ([mod.rs](mod.rs), [device.toml](device.toml)): the
JD9165 7" glass on MIPI-DSI, the GT911, the ES8311, and the ESP32-C6 on SDIO running Guition's
ESP-Hosted slave as the co-processor. Guition's images are not published as files but inside the
board's package (`JC1060P470C_I_W.zip`, behind a shard-downloading page), which
`scripts/guition/fetch.sh` fetches and unpacks (the `build` entries in [firmware.toml](firmware.toml)).
Proven with the package's factory image V1.5 (ESP-Brookesia's phone launcher): it brings the C6 up
over ESP-Hosted and shows its home screen; a tap opens Settings. The package's xiaozhi v1.1.2
reaches Wi-Fi configuration: its access point runs on the C6 and it plays its prompt (its LED
driver needs the P4's RMT, [periph.rs](../../../../crates/soc/esp32p4/src/periph.rs)).

Known discrepancies: the GT911's factory configuration is taken to report 800 × 480 (the factory
image scales the points from that range; the glass is 1024 × 600); the backlight's PWM is not
modelled (on); the amplifier is taken as on; the RTC, charger, microSD and WS2812 are not
modelled (xiaozhi drives the LED on GPIO 26 through the RMT, which runs, but nothing shows it);
the board's size is an estimate.

## Summary

- SoC: ESP32-P4 (QFN104 bare chip; ESP32-P4NRW32 per Electronics-Lab, 32 MB in-package PSRAM), 2 cores at 400 MHz; 16 MB flash, 32 MB hex (in-package, ESPHome psram mode: hex) PSRAM; Wi-Fi co-processor ESP32-C6 (co-processor)
- Display: 7.0" 1024x600 IPS LCD (JD9165, MIPI-DSI); touch GT911 (Goodix)
- Audio: ES8311 + NS4150; mics: 1 x MSM381A3729H9CP; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-P4](../../../../crates/soc/esp32p4) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| mic | [MSM381A3729H9BPC](../../../../crates/chips/src/audio/msm381a3729h9bpc) | analog |
| display | [JD9165](../../../../crates/chips/src/display/jd9165) | MIPI-DSI |
| touch | [GT911](../../../../crates/chips/src/touch/gt911) | I2C |
| power | [IP5306](../../../../crates/chips/src/power/ip5306) | I2C or none |
| radio | [ESP32-C6 (co-processor)](../../../../crates/soc/esp32c6) | SDIO (ESP-Hosted) |
| rtc | [RX8025T](../../../../crates/chips/src/rtc/rx8025t) | I2C |

Other parts: W25Q128 (16 MB SPI NOR flash); CH340C (USB-UART); WS2812 (1 RGB LED); microSD (TF) slot (storage, 4-bit SDMMC)

## Links

- product: https://www.cnx-software.com/2025/05/06/7-inch-esp32-p4-wireless-touchscreen-display-supports-guition-designer-for-lvgl-arduino-and-esp-idf-programming/
- wiki: https://spotpear.com/wiki/ESP32-P4-Display-7inch-TouchScreen-JC1060P470C.html
- schematic: https://cdn.static.spotpear.cn/uploads/picture/learn/ESP32/ESP32-P4-7inch/Schematic.rar
- datasheet: https://cdn.static.spotpear.cn/uploads/picture/learn/ESP32/ESP32-P4-7inch/Driver_IC_Data_Sheet.rar
- firmware: [Guition vendor package JC1060P470C_I_W (demos, drivers, schematic)](http://pan.jczn1688.com/directlink/1/HMI%20display/JC1060P470C_I_W.zip)
- firmware: [ESPHome mipi_dsi model JC1060P470 / JC1060P470-V2](https://github.com/esphome/esphome/blob/dev/esphome/components/mipi_dsi/models/guition.py)
- firmware: [RealDeco xiaozhi-esphome hardware pack (under development)](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Under_Development/Modular/HW/guition_7.0_hw.yaml)
- firmware: [jtenniswood esphome-media-player device](https://github.com/jtenniswood/esphome-media-player/tree/main/devices/guition-esp32-p4-jc1060p470)
- sources: [cdn.static.spotpear.cn](https://cdn.static.spotpear.cn/uploads/picture/learn/ESP32/ESP32-P4-7inch/Schematic.rar), [electronics-lab.com](https://www.electronics-lab.com/esp32-display-module-comes-with-7-inch-ips-screen-capacitive-touch-and-arduino-support/), [esphome-media-player: device/device.yaml](https://github.com/jtenniswood/esphome-media-player/blob/main/devices/guition-esp32-p4-jc1060p470/device/device.yaml)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- inputs: BOOT button (SW3 to BOOTMODE/GPIO35 per schematic); RESET button (CHIP_PU); capacitive touch; SW1 battery/boost key on IP5306
- battery: 2-pin Li-ion connector (BAT+/BAT-); voltage on GPIO52 via 68k/100k divider (schematic) - RealDeco reads GPIO53

## Confidence

medium - Audio, power, RTC, flash and C6 from the schematic Spotpear distributes for JC1060P470C (sheet watermark 'Kevincoooool'); not cross-checked against Guition's own zip (served as HTML, not fetched). PSRAM 32 MB from Spotpear/Electronics-Lab and ESPHome hex mode. Mic DIN pin conflict between schematic (GPIO11) and RealDeco YAML (GPIO48). NS4150 watts, speaker spec, panel maker and C6 module part not confirmed from primary source. Controller maker (Jadard for JD9165) from part-family knowledge, not a fetched datasheet.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 3 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 3 with console checks, 3 with a golden recorded from the emulator; they reached 3 of 6 modelled parts, not ip5306, ns4150b, sdcard ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
