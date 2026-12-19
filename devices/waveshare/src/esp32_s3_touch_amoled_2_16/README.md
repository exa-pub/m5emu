# Waveshare ESP32-S3-Touch-AMOLED-2.16

ESP32-S3 board with a 2.16" 480x480 AMOLED (CO5300, QSPI) display; audio: ES8311 + ES7210 + NS4150B.

Research records: `waveshare-esp32-s3-touch-amoled-2.16` (fit ideal). Emulated as `--device esp32-s3-touch-amoled-2.16` ([mod.rs](mod.rs),
[device.toml](device.toml)): the CO5300 AMOLED on quad SPI, the CST9220 touch panel, the AXP2101,
the ES8311 with the NS4150B, the ES7210, the PCF85063A, the QMI8658, the BOOT, KEY and PWR keys.
Proven with Waveshare's factory firmware (its launcher) and xiaozhi v2.6.0 (Wi-Fi setup screen;
BOOT starts the audio test).

Known discrepancies: the glass is taken to be a quarter turn from the CO5300's scan, with 480
gates: Waveshare's BSP initialises it with MADCTL A0h (which it names `ROTATE_270`) and the
factory launcher is upright so, as in Waveshare's product photo; xiaozhi v2.6.0's configuration
(DISPLAY_SWAP_XY and MIRROR_X/Y false) makes its driver end with MADCTL 00h, so its picture is a
quarter turn round, as it would be on the board: xiaozhi's bug, not the model's. The board has no IO expander (xiaozhi's TCA9554 code is for the AMOLED-1.75
it shares the file with); the AXP2101's start-up programming (ALDO1 on) is a guess; the microSD
card in SDMMC mode is not modelled.

## Summary

- SoC: ESP32-S3R8, 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: 2.16" 480x480 AMOLED (CO5300, QSPI); touch CST9220 (Hynitron)
- Audio: ES8311 + ES7210 + NS4150B; mics: 2 x analog MEMS; duplex full, echo reference board-loopback (ES7210 MIC3 from the codec's output, per the schematic; wired in the model)

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| display | [CO5300](../../../../crates/chips/src/display/co5300) | QSPI |
| touch | [CST9220](../../../../crates/chips/src/touch/cst9220) | I2C |
| power | [AXP2101](../../../../crates/chips/src/power/axp2101) | I2C |
| rtc | [PCF85063A](../../../../crates/chips/src/rtc/pcf85063a) | I2C |
| imu | [QMI8658](../../../../crates/chips/src/motion/qmi8658) | I2C |

Other parts: XM25QH128DHIQT (16 MB SPI flash); TF card slot (SD over SPI)

## Links

- firmware to test with: [firmware.toml](firmware.toml)
- product: https://www.waveshare.com/esp32-s3-touch-amoled-2.16.htm
- wiki: https://docs.waveshare.com/ESP32-S3-Touch-AMOLED-2.16
- schematic: https://files.waveshare.com/wiki/ESP32-S3-Touch-AMOLED-2.16/ESP32-S3-Touch-AMOLED-2.16-Schematic.pdf
- firmware: [Waveshare demos (Arduino/ESP-IDF)](https://github.com/waveshareteam/ESP32-S3-Touch-AMOLED-2.16)
- firmware: [ESP-IDF BSP waveshare/esp32_s3_touch_amoled_2_16](https://components.espressif.com/components/waveshare/esp32_s3_touch_amoled_2_16)
- firmware: [esp-brookesia board](https://github.com/espressif/esp-brookesia/tree/master/hal/brookesia_hal_boards/boards/waveshare)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-s3-touch-amoled-2.16)

## Looks

- white injection-moulded cube case 46 x 46 x 22.5 mm (R5.8 corners); top edge: 3 round buttons on 10 mm pitch (back label left to right: +/KEY, PWR, BOOT/-); left side: microSD slot and mic hole; bottom: USB-C (8.6 mm from the front) and a mic hole; back: 4 screws on 37 x 34 mm; 38.99 x 38.99 mm AMOLED window (glass 43.3 mm); [dimensions](https://docs.waveshare.com/ESP32-S3-Touch-AMOLED-2.16#dimensions)
- mechanical: [zip](https://github.com/waveshareteam/ESP32-S3-Touch-AMOLED-2.16/blob/main/dimensions/ESP32-S3-Touch-AMOLED-2.16.zip)
- inputs: BOOT button (GPIO0); PWR button (AXP2101 PWRON); user button KEY3 (GPIO18); capacitive touch; IMU QMI8658A (QST)
- battery: MX1.25 2-pin 3.7 V Li-po header (GH1.25 on schematic); optional 1000 mAh battery
- ports and extras: chip antenna, IPEX1 external antenna by resistor change

## Confidence

high - Schematic read (U1 ESP32-S3R8, U2 XM25QH128DHIQT, U4 PCF85063ATL, U5 QMI8658A, U6 ES8311, U7 ES7210, U8 NS4150B). Touch CST9220 per docs/product page; xiaozhi uses the cst9217 driver. No TCA9554 on the schematic although xiaozhi code initialises one. Display 480x480 with rounded corners (xiaozhi DISPLAY_CORNER_INSET 48). Mic and speaker parts unlabeled.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 2 with a golden recorded from the emulator; they reached 7 of 8 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 2 guesses marked in the code.
