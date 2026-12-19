# Alientek ATK-DNESP32S3-BOX (正点原子)

ESP32-S3 box with a 2.4" 320x240 TFT LCD (ST7789V) on an 8-bit 8080 bus. Two hardware revisions
exist: V1.1 with an ES8311 codec, and one with an NS4168 amplifier and an I2S microphone.

Emulated as `--device atk-dnesp32s3-box`, the V1.1 with the ES8311 ([mod.rs](mod.rs),
[device.toml](device.toml)), firmware in [firmware.toml](firmware.toml). The module, its memory
and the ES8311 are confirmed by the vendor's blog, the board photo and a hands-on port (muse
V1.1). Not modelled: the QMI8658, the buzzer, the TF card and the NS4168 version.

## Summary

- SoC: ESP32-S3R8, in ATK-MWS3S N16R8 (Alientek module, ESP32-S3R8 + 16 MB flash), 2 cores at
  240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: 2.4" 320x240 TFT LCD (ST7789V, 8080)
- Audio: ES8311; mics: 1 x unnamed; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | 8080 |
| ioexp | [XL9555](../../../../crates/chips/src/io_expander/xl9555) | I2C |
| imu | [QMI8658](../../../../crates/chips/src/motion/qmi8658) | I2C |
| amp (alt) | [NS4168](../../../../crates/chips/src/audio/ns4168) | I2S |

Other parts: CH343P (USB-UART bridge)

## Links

- product: https://www.openedv.com/docs/boards/esp32/ATK-DNESP32S3BVXX.html
- wiki: https://www.openedv.com/thread-350585-1-1.html
- [Zephyr board dnesp32s3b](https://github.com/zephyrproject-rtos/zephyr/tree/main/boards/alientek/dnesp32s3b):
  [index.rst](https://github.com/zephyrproject-rtos/zephyr/blob/main/boards/alientek/dnesp32s3b/doc/index.rst),
  [rendered](https://nrfconnectdocs.nordicsemi.com/ncs/latest/zephyr/boards/alientek/dnesp32s3b/doc/index.html)
  (calls the NS4168 a codec; it is an amplifier)
- [xiaozhi board alientek/atk-dnesp32s3-box](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/alientek/atk-dnesp32s3-box)
- [Alientek examples, Baidu pan A盘](https://pan.baidu.com/s/1lZv9rcRSKSvGGHWSXGNstQ)
- [muse-gadget-sdk atk-box profile (V1.1)](https://github.com/facebookincubator/muse-gadget-sdk/blob/main/esp32/devices/atk-dnesp32s3-box.md)
  and its [PR 133](https://github.com/facebookincubator/muse-gadget-sdk/pull/133)
- [gj6311004/atkb-box-netradio](https://github.com/gj6311004/atkb-box-netradio),
  [cnblogs.com](https://www.cnblogs.com/zdyz/p/18715431)

## Looks

- keys: K0 = BOOT (GPIO 0), K1 (XL9555 P0.4), K2 (XL9555 P0.3), RESET; an optional capacitive
  touch panel on some units (controller unknown; xiaozhi does not use it); QMI8658A 6-axis IMU
  (QST, per Zephyr); ambient light sensor, buzzer, red and blue user LED
- ports: 2x PH2.0 UART, 3x2 GPIO header

## Known discrepancies

- The XL9555's P0.5 is taken to read high at reset on the ES8311 version (xiaozhi tells the
  versions apart by it) and to enable the amplifier while high.
- The glass's mounting is what xiaozhi's swap and mirror imply.
- Unverified: the amplifier, the mics, the touch controller and the speaker's rating.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden (recorded here); they reached 3 of 3 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 1 guess marked in the code.
