# Waveshare ESP32-C6-Touch-LCD-2.8

ESP32-C6 board with a 2.8" 240x320 IPS LCD (ST7789, SPI) display; audio: ES8311 + NS4150B.

Research records: `waveshare-esp32-c6-touch-lcd-2.8` (fit poor).

`esp32-c6-touch-lcd-2.8`: parts on pins and wiring in [mod.rs](mod.rs), the description and
looks in [device.toml](device.toml). Emulated: the factory firmware (its launcher, the CH32V003
expander releasing the panel's reset and driving the backlight's PWM). xiaozhi v2.6.0 has no
build for this board.

## Summary

- SoC: ESP32-C6, in ESP32-C6-WROOM-1, 1 cores at 160 MHz; 16 MB flash, no PSRAM
- Display: 2.8" 240x320 IPS LCD (ST7789, SPI); touch CST3530
- Audio: ES8311 + NS4150B; mics: 1 x analog MEMS; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-C6](../../../../crates/soc/esp32c6) |  |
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
- product: https://www.waveshare.com/esp32-c6-touch-lcd-2.8.htm
- wiki: https://docs.waveshare.com/ESP32-C6-Touch-LCD-2.8
- schematic: https://raw.githubusercontent.com/waveshareteam/ESP32-C6-Touch-LCD-2.8/main/hardware/schematic/ESP32-C6-Touch-LCD-2.8.pdf
- firmware: [Waveshare demos and factory firmware (ESP-IDF/Arduino)](https://github.com/waveshareteam/ESP32-C6-Touch-LCD-2.8)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-c6-touch-lcd-2.8)

## Looks

- bare board, no case (same outline as the ESP32-C5-Touch-LCD-2.8, estimate); [dimensions](https://docs.waveshare.com/ESP32-C6-Touch-LCD-2.8#dimensions)
- mechanical: [PDF](https://github.com/waveshareteam/ESP32-C6-Touch-LCD-2.8/blob/main/hardware/mechanical/ESP32-C6-Touch-LCD-2.8.pdf), [DXF](https://github.com/waveshareteam/ESP32-C6-Touch-LCD-2.8/blob/main/hardware/mechanical/ESP32-C6-Touch-LCD-2.8.dxf), [STEP](https://github.com/waveshareteam/ESP32-C6-Touch-LCD-2.8/blob/main/hardware/mechanical/ESP32-C6-Touch-LCD-2.8.stp)
- inputs: BOOT button; PWR button (power latch Key1); RESET button; capacitive touch; IMU QMI8658 (QST)
- battery: MX1.25 2-pin 3.7 V Li-po header
- ports and extras: IEEE 802.15.4 (Zigbee 3.0 / Thread)

## Confidence

high - Schematic read: U3 ES8311, U4 NS4150B, U11 CH32V003F4U6, U2 ETA6098, U9 module. Flash conflict: the schematic symbol says ESP32-C6-WROOM-1-N8 (8 MB), while product page, docs, Waveshare README and xiaozhi say 16 MB; 16 MB recorded, unverified on hardware. Same PCB family as the C5-Touch-LCD-2.8. Mic and speaker parts not given.

## Known discrepancies

- The board runs as on USB: the PWR key (the latch of the cell) changes nothing the SoC sees.
- The CH32V003's expander firmware is modelled from its ESP-IDF driver; what its pins read while
  they are outputs, the pull-up on inputs and the ADC's value are guesses (see its README).
- The QMI8658 is taken at 0x6B (Waveshare's Arduino example), not read off the schematic.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 0 with console checks, 2 with a golden recorded from the emulator; they reached 8 of 10 modelled parts, not eta6098, ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
