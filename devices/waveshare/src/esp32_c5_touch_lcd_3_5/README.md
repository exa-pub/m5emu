# Waveshare ESP32-C5-Touch-LCD-3.5

Emulated as `esp32-c5-touch-lcd-3.5`, the kit without a camera. Parts on pins and wiring:
[mod.rs](mod.rs); description and looks: [device.toml](device.toml); official firmware:
[firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-C5, in ESP32-C5-WROOM-1U-N32R8, 1 cores at 240 MHz; 32 MB flash, 8 MB quad PSRAM
- Display: 3.5" 320x480 IPS LCD (ST7796, SPI; panel JHD0350A007V1, maker not stated; its
  connector also routes QSPI nets, but product, docs and xiaozhi use 4-wire SPI); touch FT6336
- Audio: ES8311 + NS4150B; mics: 1 x analog MEMS (mic and speaker parts not given); duplex full,
  echo reference codec-internal
- Camera: BF3901 (optional, -C SKUs)

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-C5](../../../../crates/soc/esp32c5) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| display | [ST7796](../../../../crates/chips/src/display/st7796) | SPI |
| touch | [FT6336](../../../../crates/chips/src/touch/ft6336u) | I2C |
| camera | [BF3901](../../../../crates/chips/src/camera/bf3901) | DVP |
| power | [AXP2101](../../../../crates/chips/src/power/axp2101) | I2C |
| ioexp | [CH32V006 (Waveshare expander firmware)](../../../../crates/chips/src/io_expander/ch32v006) | I2C |
| rtc | [PCF85063A](../../../../crates/chips/src/rtc/pcf85063a) | I2C |
| imu | [QMI8658](../../../../crates/chips/src/motion/qmi8658) | I2C |
| sensor | [SHTC3](../../../../crates/chips/src/sensor/shtc3) | I2C |

Other parts: TF card slot (microSD over SPI, shared with the LCD bus)

## Links

- product: https://www.waveshare.com/esp32-c5-touch-lcd-3.5.htm
- wiki: https://docs.waveshare.com/ESP32-C5-Touch-LCD-3.5
- schematic: https://raw.githubusercontent.com/waveshareteam/ESP32-C5-Touch-LCD-3.5/main/hardware/schematic/ESP32-C5-Touch-LCD-3.5.pdf
- firmware: [Waveshare demos and factory firmware (ESP-IDF/Arduino)](https://github.com/waveshareteam/ESP32-C5-Touch-LCD-3.5)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-c5-touch-lcd-3.5)

## Looks

- black case ("-C" version): 95.11 x 63.67 x 14.10 mm, R7.3 corners, visible 73.44 x 48.96 mm
  (10.84 mm from the right, 7.34 mm from the top edge); bottom edge: PWR, RST, BOOT buttons, a
  mic slit and the microSD slot; right edge: USB-C and two holes; back: 2x20 header, BF3901
  camera, 4 rubber feet; [dimensions](https://docs.waveshare.com/ESP32-C5-Touch-LCD-3.5#dimensions),
  [STEP](https://github.com/waveshareteam/ESP32-C5-Touch-LCD-3.5/blob/main/hardware/mechanical/ESP32-C5-Touch-LCD-3.5-STP.stp)
- inputs: BOOT button; PWR button (via AXP2101 / CH32V006 EXIO6); RESET button; capacitive
  touch; IMU QMI8658 (QST)
- battery: MX1.25 2-pin 3.7 V Li-po header
- ports and extras: IEEE 802.15.4 (Zigbee 3.0 / Thread); IPEX antenna (WROOM-1U)

## Known discrepancies

- The BF3901 of the -C kits (on the C5's PARLIO camera port) is not modelled.
- The CH32V006's firmware is taken to be the CH32V003's.
- That the PWR key also reaches EXIO6, the QMI8658's address and the AXP2101's start-up
  programming are guesses.
- The places of the keys and ports are estimates.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 2 with a golden (recorded here); they reached 9 of 10 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 2 guesses marked in the code.
