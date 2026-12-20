# Waveshare ESP32-S3-Touch-LCD-3.49

Emulated as `esp32-s3-touch-lcd-3.49` (V1) and `esp32-s3-touch-lcd-3.49-v2`. Parts on pins and
wiring: [mod.rs](mod.rs); description and looks: [device.toml](device.toml); official firmware:
[firmware.toml](firmware.toml). xiaozhi draws upright on the bar panel, so on the landscape case
its text runs sideways, as on the device.

## Common to all variants

- SoC: ESP32-S3R8, 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: 3.49" 172x640 IPS LCD (AXS15231B, QSPI); touch AXS15231B (integrated, I2C 0x3B)
- Audio: ES8311 + ES7210 + NS4150B; mics: 2 x analog MEMS (part unlabeled; Waveshare calls them
  digital, the schematic shows 4-pin mics AC-coupled into the ES7210's differential MIC1/MIC2);
  duplex full, echo reference board-loopback (ES7210 MIC3 from the codec's output, per the
  schematic; wired in the model)
- Power: no PMIC (Waveshare's text says "power management chip"; the schematic has an ETA6098
  and an MP1605); speaker not specified

## Variants

The one published schematic has 0R options for both pinouts and does not say which revision it
shows.

- V1 (discontinued): backlight PWM on GPIO8, LCD reset on GPIO21, no TP_INT.
- V2 (silkscreen Rev1.1, all units shipped since 2026-06-08): TP_INT brought out, battery charge
  current changed, LCD_TE/LCD_RESET and LCD_BL/EXIO_INT swapped (backlight GPIO42, GPIO8 = TCA9554
  INT, LCD reset through EXIO5).

## Parts

| Function | Part | Bus | Only on |
| --- | --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |  |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |  |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |  |
| display | [AXS15231B](../../../../crates/chips/src/display/axs15231b) | QSPI |  |
| touch | [AXS15231B (integrated touch)](../../../../crates/chips/src/display/axs15231b) |  |  |
| power | [ETA6098](../../../../crates/chips/src/power/eta6098) | none |  |
| ioexp | [TCA9554](../../../../crates/chips/src/io_expander/tca9554) | I2C |  |
| rtc | [PCF85063A](../../../../crates/chips/src/rtc/pcf85063a) | I2C |  |
| imu | [QMI8658](../../../../crates/chips/src/motion/qmi8658) | I2C |  |

Other parts: W25Q128JVSI (16 MB SPI flash); TF card slot (SPI storage)

## Links

- product: https://www.waveshare.com/esp32-s3-touch-lcd-3.49.htm
- wiki: https://docs.waveshare.com/ESP32-S3-Touch-LCD-3.49
- schematic: https://files.waveshare.com/wiki/ESP32-S3-Touch-LCD-3.49/ESP32-S3-Touch-LCD-3.49-Schematic.pdf
- firmware: [Waveshare demos (ESP-IDF/Arduino)](https://github.com/waveshareteam/ESP32-S3-Touch-LCD-3.49)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-s3-touch-lcd-3.49), [V2](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-s3-touch-lcd-3.49-v2)
- firmware: [ESPHome (RealDeco, community)](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Waveshare/Waveshare_3.49-Blue.yaml)

## Looks

- blue case 98.5 x 34.8 mm, glass 92.69 x 28.99 mm, visible 84.00 x 22.58 mm; Case A (18650)
  31.8 mm deep, Case B (Li-po) 22.8 mm; top edge: reset, power and backlight(?) buttons, LED, mic
  hole, two holes; Case A has a speaker grille;
  [dimensions](https://docs.waveshare.com/ESP32-S3-Touch-LCD-3.49#dimensions)
- inputs (both): BOOT button; PWR button (GPIO16, soft power latch SYS_EN via TCA9554 EXIO6);
  RESET button; capacitive touch; IMU QMI8658 (QST)
- battery (both): 18650 cell (Case A) or 3.7 V Li-po (Case B), MX1.25 2-pin; optional per SKU

## Known discrepancies

- Not modelled: the battery latch, the cell voltage, the RESET key.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 4 proofs on 2 of 2 devices ([firmware.toml](firmware.toml)), 1 with console checks, 4 with a golden (recorded here); they reached 6 of 9 modelled parts, not eta6098, ns4150b, sdcard ([coverage](../../../../docs/coverage.json)).
- E3: 3 unit tests.
- E1: 1 guess marked in the code.
