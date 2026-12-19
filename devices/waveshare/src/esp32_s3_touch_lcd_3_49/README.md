# Waveshare ESP32-S3-Touch-LCD-3.49

ESP32-S3 board with a 3.49" 172x640 IPS LCD (AXS15231B, QSPI) display; audio: ES8311 + ES7210 + NS4150B. 2 variants below.

Research records: `waveshare-esp32-s3-touch-lcd-3.49--v1`, `waveshare-esp32-s3-touch-lcd-3.49--v2` (fit ideal). Emulated as `--device esp32-s3-touch-lcd-3.49` (V1) and `--device esp32-s3-touch-lcd-3.49-v2` ([mod.rs](mod.rs), [device.toml](device.toml)). xiaozhi v2.6.0 (both builds) boots to Wi-Fi configuration on the bar panel (it draws upright, so on the landscape case the text runs sideways, as on the device), reads the touch panel and plays its prompt through the ES8311 and the NS4150B. The factory program shows its colour test and its test screen, with the BLE and Wi-Fi devices its scans find (the world's BLE peers, through the S3's own controller). Not modelled: the battery latch, the cell voltage, the RESET key.

## Common to all variants

- SoC: ESP32-S3R8, 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: 3.49" 172x640 IPS LCD (AXS15231B, QSPI); touch AXS15231B (integrated, I2C 0x3B)
- Audio: ES8311 + ES7210 + NS4150B; mics: 2 x analog MEMS; duplex full, echo reference board-loopback (ES7210 MIC3 from the codec's output, per the schematic; wired in the model)

## Variants

### V1

- no difference recorded in the research

### V2

- no difference recorded in the research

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

- firmware to test with: [firmware.toml](firmware.toml)
- product: https://www.waveshare.com/esp32-s3-touch-lcd-3.49.htm
- wiki: https://docs.waveshare.com/ESP32-S3-Touch-LCD-3.49
- schematic: https://files.waveshare.com/wiki/ESP32-S3-Touch-LCD-3.49/ESP32-S3-Touch-LCD-3.49-Schematic.pdf
- firmware: [Waveshare demos (ESP-IDF/Arduino)](https://github.com/waveshareteam/ESP32-S3-Touch-LCD-3.49)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-s3-touch-lcd-3.49)
- firmware: [ESPHome (RealDeco, community)](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Waveshare/Waveshare_3.49-Blue.yaml)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-s3-touch-lcd-3.49-v2)

## Looks

- blue case 98.5 x 34.8 mm, glass 92.69 x 28.99 mm, visible 84.00 x 22.58 mm; Case A (18650) 31.8 mm deep, Case B (Li-po) 22.8 mm; top edge: reset, power and backlight(?) buttons, LED, mic hole, two holes; Case A has a speaker grille; [dimensions](https://docs.waveshare.com/ESP32-S3-Touch-LCD-3.49#dimensions)
- V1: inputs: BOOT button; PWR button (GPIO16, soft power latch SYS_EN via TCA9554 EXIO6); RESET button; capacitive touch; IMU QMI8658 (QST)
- V1: battery: 18650 cell (Case A) or 3.7 V Li-po (Case B), MX1.25 2-pin; battery optional per SKU
- V2: inputs: BOOT button; PWR button (GPIO16, soft power latch SYS_EN via TCA9554 EXIO6); RESET button; capacitive touch; IMU QMI8658 (QST)
- V2: battery: 18650 cell (Case A) or 3.7 V Li-po (Case B), MX1.25 2-pin; battery optional per SKU

## Confidence

V1: high - V1 (discontinued): backlight PWM GPIO8, LCD reset GPIO21, no TP_INT. One published schematic with 0R options for both pinouts (which revision it shows is not marked). Waveshare calls the mics 'digital'; the schematic shows 4-pin mics (VDD/GND/GND/DAT) AC-coupled into ES7210 MIC1/MIC2 differential inputs, so analog MEMS; part unlabeled. Waveshare text says 'power management chip' but the schematic has no PMIC (ETA6098 + MP1605). Speaker not specified.; V2: high - V2 (silkscreen Rev1.1, all units shipped since 2026-06-08): TP_INT exposed, battery charge current optimized, LCD_TE/LCD_RESET swapped, LCD_BL/EXIO_INT swapped (backlight GPIO8 -> GPIO42, GPIO8 = TCA9554 INT, LCD reset via EXIO5). One published schematic with 0R options for both pinouts (which revision it shows is not marked). Waveshare calls the mics 'digital'; the schematic shows 4-pin mics (VDD/GND/GND/DAT) AC-coupled into ES7210 MIC1/MIC2 differential inputs, so analog MEMS; part unlabeled. Waveshare text says 'power management chip' but the schematic has no PMIC (ETA6098 + MP1605). Speaker not specified.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 4 proofs on 2 of 2 devices ([firmware.toml](firmware.toml)), 1 with console checks, 4 with a golden recorded from the emulator; they reached 6 of 9 modelled parts, not eta6098, ns4150b, sdcard ([coverage](../../../../docs/coverage.json)).
- E3: 3 unit tests.
- E1: 1 guess marked in the code.
