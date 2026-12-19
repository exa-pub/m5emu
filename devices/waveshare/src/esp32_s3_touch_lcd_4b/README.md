# Waveshare ESP32-S3-Touch-LCD-4B

ESP32-S3 board with a 4.0" 480x480 IPS LCD (ST7701, RGB) display; audio: ES8311 + ES7210 + NS4150B.

Research records: `waveshare-esp32-s3-touch-lcd-4b` (fit ideal). Emulated as `--device esp32-s3-touch-lcd-4b` ([mod.rs](mod.rs), [device.toml](device.toml)). The factory image sets the ST7701S up over the 3-wire SPI it bit-bangs through the TCA9554, boots to its esp-brookesia launcher on the RGB interface, opens its apps by touch (GT911) and its spectrum analyser hears the page's microphone through the ES7210; xiaozhi v2.6.0 boots to Wi-Fi configuration and plays its prompt through the ES8311 and the NS4150B (enabled by the expander's EXIO3). The order of the two side keys is a guess.

## Summary

- SoC: ESP32-S3R8, in ESP32-S3-WROOM-1-N16R8, 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: 4.0" 480x480 IPS LCD (ST7701, RGB); touch GT911
- Audio: ES8311 + ES7210 + NS4150B; mics: 2 x analog MEMS; duplex full, echo reference board-loopback (ES7210 MIC3 from the codec's output, per the schematic; wired in the model)

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| display | [ST7701S](../../../../crates/chips/src/display/st7701s) | RGB |
| touch | [GT911](../../../../crates/chips/src/touch/gt911) | I2C |
| power | [AXP2101](../../../../crates/chips/src/power/axp2101) | I2C |
| ioexp | [TCA9554](../../../../crates/chips/src/io_expander/tca9554) | I2C |
| rtc | [PCF85063A](../../../../crates/chips/src/rtc/pcf85063a) | I2C |
| imu | [QMI8658](../../../../crates/chips/src/motion/qmi8658) | I2C |

Other parts: CH343P (USB-UART bridge); EMH4T2R (dual transistor for DTR/RTS auto-reset)

## Links

- firmware to test with: [firmware.toml](firmware.toml)
- product: https://www.waveshare.com/esp32-s3-touch-lcd-4b.htm
- wiki: https://docs.waveshare.com/ESP32-S3-Touch-LCD-4B
- schematic: https://files.waveshare.com/wiki/ESP32-S3-Touch-LCD-4B/ESP32-S3-Touch-LCD-4B.pdf
- firmware: [Waveshare demos (ESP-IDF/Arduino)](https://github.com/waveshareteam/ESP32-S3-Touch-LCD-4B)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-s3-touch-lcd-4b)

## Looks

- white 86-type panel 86.5 x 86.5 x 14 mm, visible 71.93 x 71.93 mm; right edge: 2 buttons, 2 USB-C; back: 2x10 header, battery socket; [dimensions](https://docs.waveshare.com/ESP32-S3-Touch-LCD-4B#dimensions)
- inputs: BOOT button; PWRKEY (AXP2101); capacitive touch (5-point); IMU QMI8658A (QST)
- battery: PH2.0 2-pin 3.7 V Li-po header
- ports and extras: second USB-C via CH343P USB-UART; 2.0 mm expansion header

## Confidence

high - Schematic read. ST7701 is initialised over 3-wire SPI bit-banged on TCA9554 pins (xiaozhi). Mic part unlabeled. Smart '86 box' wall-panel form factor.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 0 with console checks, 2 with a golden recorded from the emulator; they reached 7 of 9 modelled parts, not ns4150b, pcf85063a ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 1 guess marked in the code.
