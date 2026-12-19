# Waveshare ESP32-C5-Touch-LCD-2.8

ESP32-C5 board with a 2.8" 240x320 IPS LCD (ST7789, SPI) display; audio: ES8311 + NS4150B.

Research records: `waveshare-esp32-c5-touch-lcd-2.8` (fit poor). Emulated as `--device esp32-c5-touch-lcd-2.8` ([mod.rs](mod.rs),
[device.toml](device.toml)): the ST7789 and the microSD card on one SPI bus, the CST3530 (at 0x58,
where Waveshare's driver reaches it), the CH32V003 expander with the resets, the amplifier's
enable and the backlight's PWM, the ES8311 with the NS4150B, the PCF85063A, the QMI8658, the SHTC3
and BOOT. Proven with Waveshare's factory firmware (its launcher; a tap opens Touch Test) and
xiaozhi v2.6.0 (Wi-Fi setup screen; BOOT starts the audio test).

Known discrepancies: the board runs as on USB (the PWR key and the battery latch change nothing);
the QMI8658's address is taken from Waveshare's other boards; places of the keys and ports are
estimates.

## Summary

- SoC: ESP32-C5, in ESP32-C5-WROOM-1-N32R8, 1 cores at 240 MHz; 32 MB flash, 8 MB quad PSRAM
- Display: 2.8" 240x320 IPS LCD (ST7789, SPI); touch CST3530
- Audio: ES8311 + NS4150B; mics: 1 x analog MEMS; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-C5](../../../../crates/soc/esp32c5) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| touch | [CST3530](../../../../crates/chips/src/touch/cst3530) | I2C |
| power | [ETA6098](../../../../crates/chips/src/power/eta6098) | none |
| ioexp | [CH32V003 (Waveshare expander firmware)](../../../../crates/chips/src/io_expander/ch32v003) | I2C |
| rtc | [PCF85063A](../../../../crates/chips/src/rtc/pcf85063a) | I2C |
| imu | [QMI8658](../../../../crates/chips/src/motion/qmi8658) | I2C |
| sensor | [SHTC3](../../../../crates/chips/src/sensor/shtc3) | I2C |

Other parts: ECJ23001-4FCBD6 (power-key latch (soft power switch, KEY/OUT pins)); TF card slot (microSD over SPI (shared with LCD bus))

## Links

- firmware to test with: [firmware.toml](firmware.toml)
- product: https://www.waveshare.com/esp32-c5-touch-lcd-2.8.htm
- wiki: https://docs.waveshare.com/ESP32-C5-Touch-LCD-2.8
- schematic: https://raw.githubusercontent.com/waveshareteam/ESP32-C5-Touch-LCD-2.8/main/hardware/schematic/ESP32-C5-Touch-LCD-2.8.pdf
- firmware: [Waveshare demos and factory firmware (ESP-IDF/Arduino)](https://github.com/waveshareteam/ESP32-C5-Touch-LCD-2.8)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-c5-touch-lcd-2.8)

## Looks

- bare board, no case: cover glass 50.54 x 73.06 mm, visible 43.20 x 57.60 mm, board 49.90 x 69.00 mm, 4 x M2.5 holes on 41 x 60 mm; BOOT/RST/BAT_PWR on the left edge, USB-C bottom; [dimensions](https://docs.waveshare.com/ESP32-C5-Touch-LCD-2.8#dimensions)
- mechanical: [PDF](https://github.com/waveshareteam/ESP32-C5-Touch-LCD-2.8/blob/main/hardware/mechanical/ESP32-C5-Touch-LCD-2.8.pdf), [DXF](https://github.com/waveshareteam/ESP32-C5-Touch-LCD-2.8/blob/main/hardware/mechanical/ESP32-C5-Touch-LCD-2.8.dxf), [STEP](https://github.com/waveshareteam/ESP32-C5-Touch-LCD-2.8/blob/main/hardware/mechanical/ESP32-C5-Touch-LCD-2.8.stp)
- inputs: BOOT button; PWR button (power latch Key1); RESET button; capacitive touch; IMU QMI8658 (QST)
- battery: MX1.25 2-pin 3.7 V Li-po header
- ports and extras: IEEE 802.15.4 (Zigbee 3.0 / Thread)

## Confidence

high - Schematic read: U5 ESP32-C5-WROOM-1-N32R8, U4 ES8311, U7 NS4150B, U9 CH32V003F4U6, U1 ETA6098. Flash: module and product page say 32 MB; Waveshare examples and xiaozhi use a 16 MB layout. Touch/LCD controllers from product page (on FPC). Mic and speaker parts not given.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 2 with a golden recorded from the emulator; they reached 8 of 10 modelled parts, not eta6098, ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
