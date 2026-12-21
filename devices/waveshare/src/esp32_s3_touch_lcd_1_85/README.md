# Waveshare ESP32-S3-Touch-LCD-1.85 / 1.85B / 1.85C

Emulated as `esp32-s3-touch-lcd-1.85b`, `esp32-s3-touch-lcd-1.85c` and `esp32-s3-touch-lcd-1.85`
(the plain 1.85). Parts on pins, wiring, description and looks:
[device.toml](device.toml); official firmware: [firmware.toml](firmware.toml). The plain 1.85's
CST816 sits on an I2C bus of its own (GPIO 1, 3).

## Common to all variants

- SoC: ESP32-S3R8, 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM

## Variants

### 1.85B (ES7210+ES8311)

- Display: 1.85" 360x360 TFT LCD (ST77916, QSPI); touch CST816S
- Audio: ES8311 + ES7210 + NS4150B; mics: 2 x analog MEMS (part unlabeled); duplex full, echo
  reference board-loopback (ES7210 MIC3 from the codec's output, per the schematic;
  wired in the model); speaker in the case on pads, its spec not given

### 1.85C (ES7210+ES8311, round)

- Display: 1.85" 360x360 TFT LCD (ST77916, QSPI); touch CST816
- Audio: same as 1.85B

### 1.85 (no codec, I2S mic+amp)

- Display: 1.85" 360x360 IPS LCD (ST77916, QSPI); touch CST816
- Audio: PCM5101APWR + APA2068KAI-TRG; mics: 1 x MSM261S4030H0R (V1) / ICS-43434 (V2.1); duplex
  full, echo reference software-only

## Parts

| Function | Part | Bus | Only on |
| --- | --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S | 1.85B, 1.85C |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM | 1.85B, 1.85C |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) | 1.85B, 1.85C |
| display | [ST77916](../../../../crates/chips/src/display/st77916) | QSPI |  |
| touch | [CST816](../../../../crates/chips/src/touch/cst816) | I2C |  |
| power | [ETA6098](../../../../crates/chips/src/power/eta6098) | none |  |
| power | [BQ27220](../../../../crates/chips/src/power/bq27220) | I2C | 1.85B |
| rtc | [PCF85063A](../../../../crates/chips/src/rtc/pcf85063a) | I2C |  |
| imu | [QMI8658](../../../../crates/chips/src/motion/qmi8658) | I2C | 1.85B, 1.85 |
| ioexp | [TCA9554](../../../../crates/chips/src/io_expander/tca9554) | I2C | 1.85C, 1.85 |
| codec | [PCM5101A](../../../../crates/chips/src/audio/pcm5101a) | I2S | 1.85C, 1.85 |
| amp (alt) | [NS8002](../../../../crates/chips/src/audio/ns8002) | analog (GPIO enable) | 1.85C |
| mic (alt) | [ICS-43434](../../../../crates/chips/src/audio/ics_43434) | I2S | 1.85C, 1.85 |
| amp | [APA2068](../../../../crates/chips/src/audio/apa2068) | analog (GPIO enable) | 1.85 |
| mic | [MSM261S4030H0R](../../../../crates/chips/src/audio/msm261s4030h0r) | I2S | 1.85 |

Other parts (1.85B): ECJ23001, its maker and exact function unverified.

## Links

- product: https://www.waveshare.com/esp32-s3-touch-lcd-1.85b.htm
- product: https://www.waveshare.com/esp32-s3-touch-lcd-1.85c.htm
- product: https://www.waveshare.com/esp32-s3-touch-lcd-1.85.htm
- wiki: https://docs.waveshare.com/ESP32-S3-Touch-LCD-1.85B
- wiki: https://docs.waveshare.com/ESP32-S3-Touch-LCD-1.85C
- wiki: https://docs.waveshare.com/ESP32-S3-Touch-LCD-1.85
- schematic: https://github.com/waveshareteam/ESP32-S3-Touch-LCD-1.85B/raw/main/hardware/ESP32-S3-Touch-LCD-1.85B%20Rev1.1.pdf
- schematic: https://files.waveshare.com/wiki/ESP32-S3-Touch-LCD-1.85C/ESP32-S3-Touch-LCD-1.85C_V2.pdf
- schematic: https://files.waveshare.com/wiki/ESP32-S3-Touch-LCD-1.85C/ESP32-S3-Touch-LCD-1.85C-Schematic.pdf
- schematic: https://files.waveshare.com/wiki/ESP32-S3-Touch-LCD-1.85/ESP32-S3-Touch-LCD-1.85.pdf
- schematic: https://files.waveshare.com/wiki/ESP32-S3-Touch-LCD-1.85/ESP32-S3-Touch-LCD-1.85_V2.1.pdf
- firmware: Waveshare demos [1.85B](https://github.com/waveshareteam/ESP32-S3-Touch-LCD-1.85B), [1.85C](https://github.com/waveshareteam/ESP32-S3-Touch-LCD-1.85C), [1.85](https://github.com/waveshareteam/ESP32-S3-Touch-LCD-1.85)
- firmware: xiaozhi config [1.85b](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-s3-touch-lcd-1.85b), [1.85c](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-s3-touch-lcd-1.85c), [1.85](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-s3-touch-lcd-1.85)
- firmware: [ESPHome (RealDeco, community)](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Waveshare/ESP32-S3-Touch-LCD-1.85C.yaml)

## Looks

- 1.85/1.85C: bare round board, glass dia. 55 mm, active dia. 45.68 mm; PWR/BOOT/RST left, USB-C
  bottom, microSD right; [dimensions](https://docs.waveshare.com/ESP32-S3-Touch-LCD-1.85C#dimensions);
  [1.85C-BOX PDF](https://github.com/waveshareteam/ESP32-S3-Touch-LCD-1.85C/blob/main/hardware/dimensions/ESP32-S3-Touch-LCD-1.85C-dimension.pdf)
- 1.85B: silver CNC aluminium badge dia. 61.6 x 14.6 mm, visible dia. 46.08 mm; edge: button,
  2 mic holes, USB-C; [dimensions](https://docs.waveshare.com/ESP32-S3-Touch-LCD-1.85B#dimensions)

## Known discrepancies

- Plain 1.85: the microphone is taken to be the V2.1 board's ICS-43434 on the right slot (the
  V1's MSM261S4030H0R answers alike); the APA2068 amplifier is taken as always on, and the power
  latch (GPIO 7) does not cut the supply.
- Not modelled: the 1.85B's PWR key (a power controller) and the SDMMC cards of the 1.85C and the
  plain 1.85.

## Wiring

Generated by `scripts/catalog.py` from the `wiring` of [device.toml](device.toml);
`m5emu --wiring <device>` prints it as JSON.

| GPIO | wired to |
| --- | --- |
| 0 | key `boot` |
| 1 | touch (cst816) reset (esp32-s3-touch-lcd-1.85b); I2C `i2c_touch` SDA (esp32-s3-touch-lcd-1.85) |
| 2 | I2S `i2s` MCLK (esp32-s3-touch-lcd-1.85b, esp32-s3-touch-lcd-1.85c); I2S `i2s_mic` WS (esp32-s3-touch-lcd-1.85) |
| 3 | lcd (st77916) reset (esp32-s3-touch-lcd-1.85b); I2C `i2c_touch` SCL (esp32-s3-touch-lcd-1.85) |
| 4 | touch (cst816) INT |
| 5 | lcd (st77916) backlight |
| 6 | driven from rtc.int, pulled up (esp32-s3-touch-lcd-1.85b); key `power` (esp32-s3-touch-lcd-1.85) |
| 7 | line `power latch` (esp32-s3-touch-lcd-1.85) |
| 8 | battery / 3.0 (esp32-s3-touch-lcd-1.85) |
| 9 | amp (ns4150b) enable; line `speaker` (esp32-s3-touch-lcd-1.85b) |
| 10 | I2C `i2c` SCL |
| 11 | I2C `i2c` SDA |
| 13 | sd (sdcard) CS (esp32-s3-touch-lcd-1.85b) |
| 14 | SPI `sd_spi` MOSI (esp32-s3-touch-lcd-1.85b); SDMMC `sd` CLK (esp32-s3-touch-lcd-1.85c, esp32-s3-touch-lcd-1.85) |
| 15 | SPI `sd_spi` SCLK (esp32-s3-touch-lcd-1.85b); amp (ns4150b) enable; line `speaker` (esp32-s3-touch-lcd-1.85c); I2S `i2s_mic` BCLK (esp32-s3-touch-lcd-1.85) |
| 16 | SPI `sd_spi` MISO (esp32-s3-touch-lcd-1.85b); SDMMC `sd` DAT0 (esp32-s3-touch-lcd-1.85c, esp32-s3-touch-lcd-1.85) |
| 17 | SDMMC `sd` CMD (esp32-s3-touch-lcd-1.85c, esp32-s3-touch-lcd-1.85) |
| 18 | lcd (st77916) TE |
| 21 | lcd (st77916) CS |
| 38 | I2S `i2s` WS (esp32-s3-touch-lcd-1.85b, esp32-s3-touch-lcd-1.85c); I2S `i2s_spk` WS (esp32-s3-touch-lcd-1.85) |
| 39 | I2S `i2s` DIN; adc (es7210) data out to the SoC (esp32-s3-touch-lcd-1.85b, esp32-s3-touch-lcd-1.85c); I2S `i2s_mic` DIN; mic (ics_43434) data out to the SoC (esp32-s3-touch-lcd-1.85) |
| 40 | SPI `qspi` SCLK |
| 46 | SPI `qspi` MOSI |
| 47 | I2S `i2s` DOUT; codec (es8311) data in from the SoC (esp32-s3-touch-lcd-1.85b, esp32-s3-touch-lcd-1.85c); I2S `i2s_spk` DOUT; dac (pcm5101a) data in from the SoC (esp32-s3-touch-lcd-1.85) |
| 48 | I2S `i2s` BCLK (esp32-s3-touch-lcd-1.85b, esp32-s3-touch-lcd-1.85c); I2S `i2s_spk` BCLK (esp32-s3-touch-lcd-1.85) |

Pins with more than one use, by the class of `scripts/pinshare.py` that explains each (its `CLASSES` say why):

| GPIO | class | uses |
| --- | --- | --- |
| 0 | strap-key | key boot; strap |
| 2 (esp32-s3-touch-lcd-1.85b, esp32-s3-touch-lcd-1.85c) | shared-mclk | i2s.mclk of `i2s` |
| 3 (esp32-s3-touch-lcd-1.85b) | strap-jtag | `gpio3` (lcd.reset); strap |
| 3 (esp32-s3-touch-lcd-1.85) | strap-jtag | i2c.scl of `i2c_touch`; strap |
| 10 | header-bus | i2c.scl of `i2c`; header I2C SCL |
| 11 | header-bus | i2c.sda of `i2c`; header I2C SDA |
| 38 (esp32-s3-touch-lcd-1.85b, esp32-s3-touch-lcd-1.85c) | i2s-duplex | i2s.WS of `i2s` |
| 46 | strap-output | spi.mosi of `qspi`; strap |
| 48 (esp32-s3-touch-lcd-1.85b, esp32-s3-touch-lcd-1.85c) | i2s-duplex | i2s.bclk of `i2s` |

| Part | Chip | Bus | Address, select | Lines |
| --- | --- | --- | --- | --- |
| lcd (esp32-s3-touch-lcd-1.85b) | st77916 | qspi | CS GPIO21 | reset gpio3, active low; backlight gpio5 |
| lcd (esp32-s3-touch-lcd-1.85c, esp32-s3-touch-lcd-1.85) | st77916 | qspi | CS GPIO21 | reset io.p1, active low; backlight gpio5 |
| codec (esp32-s3-touch-lcd-1.85b, esp32-s3-touch-lcd-1.85c) | es8311 | i2c | 0x18 |  |
| adc (esp32-s3-touch-lcd-1.85b, esp32-s3-touch-lcd-1.85c) | es7210 | i2c | 0x40 | echo reference: inputs 3 hear codec |
| rtc | pcf85063a | i2c | 0x51 |  |
| touch (esp32-s3-touch-lcd-1.85b) | cst816 | i2c | 0x15 | reset gpio1, active low |
| touch (esp32-s3-touch-lcd-1.85c) | cst816 | i2c | 0x15 | reset io.p0, active low |
| touch (esp32-s3-touch-lcd-1.85) | cst816 | i2c_touch | 0x15 | reset io.p0, active low |
| imu (esp32-s3-touch-lcd-1.85b, esp32-s3-touch-lcd-1.85) | qmi8658 | i2c | 0x6b |  |
| gauge (esp32-s3-touch-lcd-1.85b) | bq27220 | i2c | 0x55 |  |
| amp (esp32-s3-touch-lcd-1.85b, esp32-s3-touch-lcd-1.85c) | ns4150b |  | after codec | enable `speaker` |
| amp (esp32-s3-touch-lcd-1.85) | — (apa2068) |  | after dac |  |
| sd (esp32-s3-touch-lcd-1.85b) | sdcard | sd_spi | CS GPIO13 |  |
| sd (esp32-s3-touch-lcd-1.85c, esp32-s3-touch-lcd-1.85) | — (microSD) | sd |  |  |
| io (esp32-s3-touch-lcd-1.85c, esp32-s3-touch-lcd-1.85) | tca9554 | i2c | 0x20 |  |
| mic (esp32-s3-touch-lcd-1.85) | ics_43434 | i2s_mic |  |  |
| dac (esp32-s3-touch-lcd-1.85) | pcm5101a | i2s_spk |  |  |

Lines (asserted when the source is high, or a rail is on, unless marked):

- `power latch`: gpio7 (esp32-s3-touch-lcd-1.85)
- `speaker`: gpio9 (esp32-s3-touch-lcd-1.85b); gpio15 (esp32-s3-touch-lcd-1.85c)

Guesses marked in the data:

- the microphone is taken to be the V2.1 board's ICS-43434

The state the model shows the board in:

- the latch does not cut the supply

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 9 proofs on 3 of 3 devices ([firmware.toml](firmware.toml)), 5 with console checks, 9 with a golden (recorded here); they reached 10 of 13 modelled parts, not eta6098, ns4150b, sdcard ([coverage](../../../../docs/coverage.json)).
- E3: no unit tests.
- E1: 1 guess marked in the code.
