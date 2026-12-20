# Waveshare ESP32-S3-Touch-LCD-4.3C

Emulated as `esp32-s3-touch-lcd-4.3c`. Parts on pins, wiring, description and looks:
[device.toml](device.toml) ([Wiring](#wiring)); official firmware: [firmware.toml](firmware.toml). The ST7262
takes no commands and shows the SoC's RGB stream. The IO expander (U10) has no part number on the
schematic; it is a CH32V003 per xiaozhi (`CUSTOM_IO_EXPANDER_I2C_CH32V003_ADDRESS`) and holds the
touch panel's reset, the backlight's enable and inverted PWM, and the amplifier.

## Summary

- SoC: ESP32-S3R8, in ESP32-S3-WROOM-1-N16R8, 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: 4.3" 800x480 IPS LCD (ST7262, RGB); touch GT911
- Audio: ES8311 + ES7210 + NS4150B; mics: 2 x analog MEMS (part unlabeled); duplex full, echo
  reference board-loopback (ES7210 MIC3 from the codec's output, per the schematic;
  wired in the model); speaker spec not given

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| display | [ST7262](../../../../crates/chips/src/display/st7262) | RGB |
| touch | [GT911](../../../../crates/chips/src/touch/gt911) | I2C |
| power | [CS8501](../../../../crates/chips/src/power/cs8501) (maker not found) | none |
| ioexp | [CH32V003 (Waveshare expander firmware)](../../../../crates/chips/src/io_expander/ch32v003) | I2C |
| rtc | [PCF85063A](../../../../crates/chips/src/rtc/pcf85063a) | I2C |

Other parts: PC817 / PC814 (optocouplers for isolated DI/DO); TF card slot (SPI storage, CS on
EXIO4); no IMU

## Links

- product: https://www.waveshare.com/esp32-s3-touch-lcd-4.3c.htm
- wiki: https://docs.waveshare.com/ESP32-S3-Touch-LCD-4.3C
- schematic: https://github.com/waveshareteam/ESP32-S3-Touch-LCD-4.3C/raw/main/hardware/schematics/ESP32-S3-Touch-LCD-4.3C-Schematics.pdf
- datasheet: https://files.waveshare.com/wiki/common/ST7262.pdf
- firmware: [Waveshare demos (ESP-IDF/Arduino)](https://github.com/waveshareteam/ESP32-S3-Touch-LCD-4.3C)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-s3-touch-lcd-4.3c)

## Looks

- black plastic case 116.3 x 79.0 x 18.0 mm, visible 95.54 x 54.36 mm (10.38 mm from left and
  top); right edge: microSD, USB-C, BOOT, RESET; bottom: 3.5 mm-pitch terminal block (6-36 V, I2C,
  5 V, isolated DI/DO); back: 2 x M4 75 mm apart; [dimensions](https://docs.waveshare.com/ESP32-S3-Touch-LCD-4.3C#dimensions)
- mechanical: [PDF](https://github.com/waveshareteam/ESP32-S3-Touch-LCD-4.3C/blob/main/hardware/dimensions/ESP32-S3-Touch-LCD-4.3C-2D.pdf), [STEP](https://github.com/waveshareteam/ESP32-S3-Touch-LCD-4.3C/blob/main/hardware/dimensions/ESP32-S3-Touch-LCD-4.3C-3D.stp)
- inputs: BOOT button; RESET button; capacitive touch (5-point); 2 isolated digital inputs DI0/DI1
- battery: MX1.25 3.7 V Li-po header (battery in the case+battery SKU)
- ports and extras: 7-36 V wide-voltage input, 2 isolated DO outputs

## Known discrepancies

- The ST7262's strapping is taken to need no mirroring.
- Not modelled: the isolated inputs and outputs, the battery and the microSD card (SDMMC).

## Wiring

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 2 with a golden (recorded here); they reached 6 of 7 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
