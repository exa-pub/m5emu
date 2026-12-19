# Waveshare ESP32-S3-Touch-LCD-7C

ESP32-S3 board with a 7.0" 800x480 IPS LCD (ST7262, RGB) display; audio: ES8389 + ES7210 + NS4150B (x2, left/right).

Research records: `waveshare-esp32-s3-touch-lcd-7c` (fit ideal). Emulated as `--device esp32-s3-touch-lcd-7c` ([mod.rs](mod.rs), [device.toml](device.toml)):
the ST7262 RGB panel (no commands; it shows the SoC's RGB stream), the GT911, the CH32V006
expander (the CH32V003 model: the touch panel's reset, the backlight's enable and PWM, the
amplifiers), the ES8389 with the NS4150Bs, the ES7210, the BQ27220, the PCF85063A and BOOT.
Proven with Waveshare's factory firmware (its launcher) and xiaozhi v2.6.0 (Wi-Fi setup screen).

Known discrepancies: the WROOM-2's octal flash is modelled as quad flash (the S3 model has no OPI
flash; the images switch to octal mode only when the eFuses say so); the factory image writes the
expander's registers as two bytes, the second taken as pins 8..15 (a guess); the backlight's PWM
duty is its brightness, as Waveshare's BSP and xiaozhi v2.6.0 both write it and as the schematic's
SY7200A boost driver with Q8 on its feedback node has it; xiaozhi never drives EXIO0 or EXIO5, so the panel's reset and supply are not taken from
them; the isolated IO, the charger and the microSD card (SDMMC) are not modelled.

## Summary

- SoC: ESP32-S3R16V, in ESP32-S3-WROOM-2-N32R16V, 2 cores at 240 MHz; 32 MB flash, 16 MB octal PSRAM
- Display: 7.0" 800x480 IPS LCD (ST7262, RGB); touch GT911
- Audio: ES8389 + ES7210 + NS4150B (x2, left/right); mics: 2 x analog MEMS; duplex full, echo reference board-loopback (ES7210 MIC3 from the codec's output, per the schematic; wired in the model)

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8389](../../../../crates/chips/src/audio/es8389) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| display | [ST7262](../../../../crates/chips/src/display/st7262) | RGB |
| touch | [GT911](../../../../crates/chips/src/touch/gt911) | I2C |
| power | [ETA6098](../../../../crates/chips/src/power/eta6098) | none |
| power | [BQ27220](../../../../crates/chips/src/power/bq27220) | I2C |
| ioexp | [CH32V006 (Waveshare expander firmware)](../../../../crates/chips/src/io_expander/ch32v006) | I2C |
| rtc | [PCF85063A](../../../../crates/chips/src/rtc/pcf85063a) | I2C |

Other parts: SN74LVC1G08DBVR (AND gate: PA enable vs headphone detect); TF card slot (storage)

## Links

- firmware to test with: [firmware.toml](firmware.toml)
- product: https://www.waveshare.com/esp32-s3-touch-lcd-7c-box.htm
- wiki: https://docs.waveshare.com/ESP32-S3-Touch-LCD-7C-BOX
- schematic: https://github.com/waveshareteam/ESP32-S3-Touch-LCD-7C/raw/main/schematic/ESP32-S3-Touch-LCD-7C-schematic.pdf
- datasheet: https://files.waveshare.com/wiki/common/ES8389_DS.pdf
- firmware: [Waveshare demos (ESP-IDF/Arduino)](https://github.com/waveshareteam/ESP32-S3-Touch-LCD-7C)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-s3-touch-lcd-7c)

## Looks

- black box 195.34 x 113.14 x 23 mm, R9.08 corners, visible 154.88 x 86.72 mm; right edge: ON/OFF switch, mic, RESET, BOOT, microSD, speaker; left edge: POWER/CHARGE/STATUS LEDs, mic, USB-C, earphone, speaker; bottom: terminal block (7-36 V, I2C, EXIO); back: 4 x M4 on 50 x 50 mm; [dimensions](https://docs.waveshare.com/ESP32-S3-Touch-LCD-7C-BOX#dimensions)
- mechanical: [PDF](https://github.com/waveshareteam/ESP32-S3-Touch-LCD-7C/blob/main/schematic/ESP32-S3-Touch-LCD-7C-BOX-2D.pdf), [DXF](https://github.com/waveshareteam/ESP32-S3-Touch-LCD-7C/blob/main/schematic/ESP32-S3-Touch-LCD-7C-BOX-2D.dxf)
- inputs: BOOT button; RESET button; capacitive touch (5-point)
- battery: PH2.0 2-pin Li-po header; RTC coin-cell holder
- ports and extras: 7-36 V wide-voltage input, wide-voltage IO screw terminal

## Confidence

high - Schematic read (text). Product page found: ESP32-S3-Touch-LCD-7C-BOX. SoC chip inside the WROOM-2-N32R16V module inferred from the module name (32 MB octal flash, 16 MB octal PSRAM, 1.8 V). ST7262/GT911 from Waveshare spec table and resources. ES8389 ADC use and headset-mic routing unverified; mic part unlabeled; speaker spec not given; no IMU.

## Known discrepancies

- The board sums both channels into the echo reference; the model takes the left one to stand for
  the sum.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 2 with a golden (recorded here); they reached 7 of 8 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
