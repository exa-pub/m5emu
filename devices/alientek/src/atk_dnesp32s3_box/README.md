# Alientek ATK-DNESP32S3-BOX (正点原子)

ESP32-S3 board with a 2.4" 320x240 TFT LCD (ST7789V, 8080) display; audio: ES8311.

Research records: `alientek-atk-dnesp32s3-box` (fit good).

Emulated as `atk-dnesp32s3-box` (the V1.1 with the ES8311; [device.toml](device.toml),
[mod.rs](mod.rs)): xiaozhi v2.6.0 draws over the 8-bit i80 bus and runs its audio test.
Not modelled: the QMI8658, the buzzer, the TF card and the NS4168 version. Guesses: P0.5 reads
high at reset on the ES8311 version, the amplifier plays while it is high, and the glass's
mounting is what xiaozhi's swap and mirror imply.

## Summary

- SoC: ESP32-S3R8, in ATK-MWS3S N16R8 (Alientek module, ESP32-S3R8 + 16 MB flash), 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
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
- wiki: https://nrfconnectdocs.nordicsemi.com/ncs/latest/zephyr/boards/alientek/dnesp32s3b/doc/index.html
- wiki: https://www.openedv.com/thread-350585-1-1.html
- firmware: [xiaozhi-esp32 board config alientek/atk-dnesp32s3-box](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/alientek/atk-dnesp32s3-box)
- firmware: [Zephyr board dnesp32s3b](https://github.com/zephyrproject-rtos/zephyr/tree/main/boards/alientek/dnesp32s3b)
- firmware: [Alientek examples, Baidu pan A盘](https://pan.baidu.com/s/1lZv9rcRSKSvGGHWSXGNstQ)
- firmware: [muse-gadget-sdk atk-box profile (V1.1)](https://github.com/facebookincubator/muse-gadget-sdk/blob/main/esp32/devices/atk-dnesp32s3-box.md)
- sources: [zephyr: doc/index.rst](https://github.com/zephyrproject-rtos/zephyr/blob/main/boards/alientek/dnesp32s3b/doc/index.rst), [github.com](https://github.com/facebookincubator/muse-gadget-sdk/pull/133), [gj6311004/atkb-box-netradio](https://github.com/gj6311004/atkb-box-netradio), [cnblogs.com](https://www.cnblogs.com/zdyz/p/18715431)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- inputs: buttons: K0 = BOOT (GPIO0), K1 (XL9555 P0.4), K2 (XL9555 P0.3), RESET; touch: optional capacitive touch on some units (controller unknown; xiaozhi does not use it); imu: QMI8658A 6-axis (QST), per Zephyr board doc; other: ambient light sensor, buzzer, red-blue user LED
- ports and extras: 2x PH2.0 UART, 3x2 GPIO header

## Confidence

medium - Module, PSRAM/flash and ES8311 confirmed by vendor blog, the board photo and a hands-on port (muse V1.1). Two hardware revisions exist (ES8311 vs NS4168 + I2S mic); amp part, mic parts, touch controller and speaker rating are unverified. Zephyr calls NS4168 a codec, but it is an amp.

## Known discrepancies

- Alientek ATK-DNESP32S3-BOX: the XL9555's P0.5 is taken to read high at reset on the ES8311 version
  (xiaozhi tells the versions apart by it) and to enable the amplifier while high.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden (recorded here); they reached 3 of 3 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 1 guess marked in the code.
