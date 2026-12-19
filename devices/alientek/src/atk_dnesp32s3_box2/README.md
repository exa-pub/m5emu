# Alientek ATK-DNESP32S3-BOX2

ESP32-S3 board with a 2.0" 240x320 TFT LCD (ST7789, 8080) display; audio: ES8389.

Research records: `alientek-atk-dnesp32s3-box2` (fit good). Emulated as `--device atk-dnesp32s3-box2` ([mod.rs](mod.rs), [device.toml](device.toml)):
the ST7789 on the 8-bit i80 bus, the ES8389, the XL9555 with the keys, the speaker's enable and
the latch, and the R (BOOT) key. Proven with xiaozhi v2.6.0's Wi-Fi build (Wi-Fi setup screen; M
starts the audio test) and its 4G build (the ML307 on GPIO 43/44, its supply on the expander's
P1.4: it registers and makes its OTA check through the module's HTTP client).

Known discrepancies: the ML307's guesses ([its README](../../../../crates/chips/src/radio/ml307/README.md)); the
amplifier behind the expander's P1.1 is not named; the SC7A20 and the battery are not modelled.

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM. 16 MB flash / 8 MB octal PSRAM reported at boot on a unit (muse port); module part not published.
- Display: 2.0" 240x320 TFT LCD (ST7789, 8080)
- Audio: ES8389; duplex full, echo reference codec-internal
- Note: Wi-Fi build is probably the same PCB without the modem (group 4, unverified).

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8389](../../../../crates/chips/src/audio/es8389) | I2C + I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | 8080 |
| modem | [ML307](../../../../crates/chips/src/radio/ml307) | UART (AT) |
| modem (alt) | [EC801E](../../../../crates/chips/src/radio/ec801e) | UART (AT) |
| modem (alt) | [NT26](../../../../crates/chips/src/radio/nt26) | UART (AT) |
| ioexp | [XL9555](../../../../crates/chips/src/io_expander/xl9555) | I2C |
| imu | [SC7A20](../../../../crates/chips/src/motion/sc7a20) | I2C |

## Links

- product: https://www.openedv.com/docs/boards/esp32/ATK-DNESP32S3B2.html
- product: https://www.cnblogs.com/zdyz/p/19195670
- wiki: https://www.openedv.com/thread-351781-1-1.html
- firmware: [xiaozhi-esp32 board config alientek/atk-dnesp32s3-box2-4g](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/alientek/atk-dnesp32s3-box2-4g)
- firmware: [Alientek BOX2 materials, Baidu pan A盘](https://pan.baidu.com/s/1jmM5nN0vtqEuhSCt2YYjUw)
- firmware: [TuyaOpen board (DNESP32S3-BOX2 Wi-Fi)](https://tuyaopen.ai/dev-boards)
- firmware: [xiaozhi-esp32 board config alientek/atk-dnesp32s3-box2-wifi](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/alientek/atk-dnesp32s3-box2-wifi)
- sources: [github.com](https://github.com/78/xiaozhi-esp32/pull/954), [github.com](https://github.com/facebookincubator/muse-gadget-sdk/pull/323)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- inputs: buttons: R = BOOT (GPIO0); L, Q, M on XL9555 P0.5/P0.6/P0.7 (M also powers on); imu: SC7A20 3-axis accelerometer (Silan), I2C 0x19, found on a unit (not used by xiaozhi)
- battery: Li-ion (capacity unknown)
- ports and extras: DIY expansion interface

## Confidence

medium - Codec, expander, display bus and pins from xiaozhi; 16 MB/8 MB octal PSRAM and SC7A20 from a hands-on port; 2.0-inch screen and 3 W speaker from the vendor blog. Module, amp, mic, charger and battery capacity unverified. 4G modem part not confirmed by vendor: xiaozhi's DualNetworkBoard auto-detects ML307/EC801E/NT26.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 2 with console checks, 2 with a golden recorded from the emulator; they reached 3 of 3 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
