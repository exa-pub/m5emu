# Waveshare ESP32-S3-Touch-AMOLED-1.75 / 1.75C

ESP32-S3 board with a 1.75" 466x466 AMOLED (CO5300, QSPI) display; audio: ES8311 + ES7210 + NS4150B.

Research records: `waveshare-esp32-s3-touch-amoled-1.75` (fit ideal). Emulated as `--device esp32-s3-touch-amoled-1.75` and `--device esp32-s3-touch-amoled-1.75c` ([mod.rs](mod.rs), [device.toml](device.toml)). Both factory images boot to their esp-brookesia launchers and open apps by touch (the panel is mounted mirrored in both axes); the 1.75C's Button Test sees BOOT on GPIO0 and the PWR key on GPIO3. xiaozhi v2.6.0 boots to Wi-Fi configuration and plays its prompt through the ES8311 and the NS4150B. The 1.75 factory image's SpecAnalyzer opens (esp-dsp rewrites the ROM's FFT table in place at 0x3FF1C050; a store to the mask ROM is dropped). Open: the AMOLED's TE output and the SD card in SDMMC mode are not modelled.

## Summary

- SoC: ESP32-S3R8, 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: 1.75" 466x466 AMOLED (CO5300, QSPI); touch CST9217 (Hynitron)
- Audio: ES8311 + ES7210 + NS4150B; mics: 2 x analog MEMS; duplex full, echo reference board-loopback (ES7210 MIC3 from the codec's output, per the schematic; wired in the model)

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| display | [CO5300](../../../../crates/chips/src/display/co5300) | QSPI |
| touch | [CST9217](../../../../crates/chips/src/touch/cst9217) | I2C |
| power | [AXP2101](../../../../crates/chips/src/power/axp2101) | I2C |
| ioexp | [TCA9554](../../../../crates/chips/src/io_expander/tca9554) | I2C |
| rtc | [PCF85063A](../../../../crates/chips/src/rtc/pcf85063a) | I2C |
| imu | [QMI8658](../../../../crates/chips/src/motion/qmi8658) | I2C |

Other parts: W25Q128JVSIQ (16 MB SPI flash); LC76GABMD (GNSS module, GPS version only); TF card slot (SD over SPI)

## Links

- firmware to test with: [firmware.toml](firmware.toml)
- product: https://www.waveshare.com/esp32-s3-touch-amoled-1.75.htm
- product: https://www.waveshare.com/esp32-s3-touch-amoled-1.75c.htm
- wiki: https://docs.waveshare.com/ESP32-S3-Touch-AMOLED-1.75
- wiki: https://www.waveshare.com/wiki/ESP32-S3-Touch-AMOLED-1.75
- schematic: https://files.waveshare.com/wiki/ESP32-S3-Touch-AMOLED-1.75/ESP32-S3-Touch-AMOLED-1.75.pdf
- schematic: https://github.com/waveshareteam/ESP32-S3-Touch-AMOLED-1.75C/raw/main/hardware/schematic/ESP32-S3-Touch-AMOLED-1.75C-schematic.pdf
- firmware: [Waveshare demos (Arduino/ESP-IDF)](https://github.com/waveshareteam/ESP32-S3-Touch-AMOLED-1.75)
- firmware: [Waveshare demos 1.75C](https://github.com/waveshareteam/ESP32-S3-Touch-AMOLED-1.75C)
- firmware: [ESP-IDF BSP waveshare/esp32_s3_touch_amoled_1_75 (and _1_75c)](https://components.espressif.com/components/waveshare/esp32_s3_touch_amoled_1_75)
- firmware: [esp-brookesia board](https://github.com/espressif/esp-brookesia/tree/master/hal/brookesia_hal_boards/boards/waveshare)
- firmware: [ESPHome community (mohoel)](https://github.com/mohoel/home-assistant-voice-display)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-s3-touch-amoled-1.75)
- sources: [docs.waveshare.com](https://docs.waveshare.com/ESP32-S3-Touch-AMOLED-1.75C)

## Looks

- 1.75C: silver CNC aluminium badge dia. 55.0 x 15.05 mm, glass dia. 48.96, active dia. 43.76 mm; 2 buttons on the right rim, mic/speaker holes and USB-C on the edge; [dimensions](https://docs.waveshare.com/ESP32-S3-Touch-AMOLED-1.75C#dimensions)
- 1.75: bare round board dia. 46 mm under dia. 48.96 mm glass, 10.4 mm thick; PWR/BOOT on the left edge, USB-C right, header at the bottom; [dimensions](https://docs.waveshare.com/ESP32-S3-Touch-AMOLED-1.75#dimensions)
- inputs: BOOT button (GPIO0); PWR button (AXP2101 PWRON); capacitive touch; IMU QMI8658 (QST)
- battery: MX1.25 2-pin 3.7 V Li-po header
- ports and extras: GNSS: Quectel LC76G (LC76GABMD) on the GPS version (-G) only, UART GPS_TXD/RXD, IPEX1 GNSS antenna; chip antenna + IPEX1 Wi-Fi option by resistor

## Confidence

high - 1.75 schematic read (U1 ESP32-S3R8, U2 W25Q128JVSIQ, U3 QMI8658, U4 PCF85063ATL, U5 TCA9554PWR, U6 ES8311, U7 NS4150B, U8 ES7210, Q1 LC76GABMD with NC/0R straps). GPS is a separate SKU (-G); the one schematic covers all 1.75 versions. 1.75C is a different board (own schematic): ES8311+ES7210+NS4150B+AXP2101+QMI8658 but no TCA9554, RTC, TF slot or GPS, flash XM25QH128DHIQT (16 MB) on the schematic while docs/product page say 32 MB (unresolved), built-in speaker in the case; xiaozhi has separate pin sets (MCLK, LCD/touch reset). Mic part unlabeled. Speaker spec 8 ohm 2 W is the bundled speaker of the 1.75 (from package list).

## Known discrepancies

- Which AXP2101 outputs its factory programming starts is a guess made from the official firmware
  (ALDO1, the audio supply); an amplifier's enable is taken to be pulled low while its GPIO floats.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 5 proofs on 2 of 2 devices ([firmware.toml](firmware.toml)), 2 with console checks, 5 with a golden (recorded here); they reached 7 of 10 modelled parts, not ns4150b, pcf85063a, sdcard ([coverage](../../../../docs/coverage.json)).
- E3: 3 unit tests.
- E1: 2 guesses marked in the code.
