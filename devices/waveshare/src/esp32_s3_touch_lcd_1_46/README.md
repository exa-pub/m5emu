# Waveshare ESP32-S3-Touch-LCD-1.46

ESP32-S3 board with a 1.46" 412x412 IPS LCD (SPD2010, QSPI) display; audio: PCM5101APWR + NS8002.

Research records: `waveshare-esp32-s3-touch-lcd-1.46` (fit good). Emulated as `--device esp32-s3-touch-lcd-1.46` ([mod.rs](mod.rs),
[device.toml](device.toml)): the SPD2010 on quad SPI with its touch, the TCA9554 with the resets,
the PCM5101A and the microphone on their own I2S ports, the QMI8658, the PCF85063A, BOOT and PWR,
the latch. Proven with Waveshare's factory firmware (its parameter page) and xiaozhi v2.6.0 (Wi-Fi
setup screen; BOOT starts the audio test).

Known discrepancies: the NS8002 is taken to be always on; the volume potentiometer and the microSD
card (SDMMC) are not modelled; the latch does not cut the supply; places are estimates.

## Summary

- SoC: ESP32-S3R8, 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: 1.46" 412x412 IPS LCD (SPD2010, QSPI); touch SPD2010 (integrated touch)
- Audio: PCM5101APWR + NS8002; mics: 1 x MSM261S4030H0R; duplex full, echo reference software-only

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [PCM5101A](../../../../crates/chips/src/audio/pcm5101a) | I2S |
| amp | [NS8002](../../../../crates/chips/src/audio/ns8002) | analog (GPIO enable) |
| mic | [MSM261S4030H0R](../../../../crates/chips/src/audio/msm261s4030h0r) | I2S |
| display | [SPD2010](../../../../crates/chips/src/display/spd2010) | QSPI |
| touch | [SPD2010 (integrated touch)](../../../../crates/chips/src/display/spd2010) |  |
| power | [ETA6098](../../../../crates/chips/src/power/eta6098) | none |
| ioexp | [TCA9554](../../../../crates/chips/src/io_expander/tca9554) | I2C |
| rtc | [PCF85063A](../../../../crates/chips/src/rtc/pcf85063a) | I2C |
| imu | [QMI8658](../../../../crates/chips/src/motion/qmi8658) | I2C |

Other parts: W25Q128JVSI (16 MB SPI flash); TF card slot (SD over SPI)

## Links

- firmware to test with: [firmware.toml](firmware.toml)
- product: https://www.waveshare.com/esp32-s3-touch-lcd-1.46b.htm
- wiki: https://docs.waveshare.com/ESP32-S3-Touch-LCD-1.46
- schematic: https://files.waveshare.com/wiki/ESP32-S3-Touch-LCD-1.46/ESP32-S3-Touch-LCD-1.46.pdf
- firmware: [Waveshare demos (Arduino/ESP-IDF)](https://github.com/waveshareteam/ESP32-S3-Touch-LCD-1.46)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-s3-touch-lcd-1.46)

## Looks

- bare round module, no case: glass 39.36 x 41.53 mm, visible dia. 36.96 mm, board 42.58 mm tall, 10.65 mm thick; PWR and BOOT on the left edge, USB-C bottom, 2x9 header on the back; [dimensions](https://docs.waveshare.com/ESP32-S3-Touch-LCD-1.46#dimensions)
- inputs: BOOT button (GPIO0); PWR button (GPIO6, power latch GPIO7); volume potentiometer (analog); capacitive touch; IMU QMI8658C (QST)
- battery: MX1.25 2-pin 3.7 V Li-po header (PH1.25 on schematic), RTC battery header
- ports and extras: ceramic antenna, IPEX1 (U.FL) external antenna by resistor change

## Confidence

high - Schematic with BOM read (U1 ETA6098, U2 PCF85063ATL, U3 W25Q128JVSI, U4 MP1605GTF-Z, U5 ESP32-S3R8, U6 MSM261S4030H0R, U7 NS8002 2.4 W, U9 PCM5101APWR, U10 QMI8658C, U11 TCA9554PWR). Census hint confirmed (no codec, I2S mic + I2S DAC/amp). Battery voltage sensing not verified. Speaker spec not given. Old product URL (waveshare.net) moved to esp32-s3-touch-lcd-1.46b.htm.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 2 with a golden recorded from the emulator; they reached 6 of 6 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
