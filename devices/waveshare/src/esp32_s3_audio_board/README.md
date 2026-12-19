# Waveshare ESP32-S3 Audio Board

ESP32-S3 board without a display; audio: ES8311 + ES7210 + NS4150B; camera: none included: 24-pin 0.5 mm DVP FPC connector (J3); xiaozhi build autodetects OV2640 / OV5640.

Research records: `waveshare-esp32-s3-audio-board` (fit ideal). Emulated as `--device esp32-s3-audio-board` ([mod.rs](mod.rs),
[device.toml](device.toml)): the ES8311 with the NS4150B, the ES7210, the TCA9555 (the amplifier's
enable, KEY1..3), the PCF85063A, the seven WS2812s and BOOT. Proven with xiaozhi v2.6.0 (BOOT
starts the audio test).

Known discrepancies: the add-on LCD and camera are not fitted, so Waveshare's factory image (an
LVGL demo for the add-on LCD) only reports its touch panel missing; the microSD card (SDMMC) is not
modelled.

## Summary

- SoC: ESP32-S3R8, 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: none
- Audio: ES8311 + ES7210 + NS4150B; mics: 2 x analog MEMS; duplex full, echo reference board-loopback (ES7210 MIC3 from the codec's output, per the schematic; wired in the model)
- Camera: none included: 24-pin 0.5 mm DVP FPC connector (J3); xiaozhi build autodetects OV2640 / OV5640

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| camera | [OV2640](../../../../crates/chips/src/camera/ov2640) | DVP |
| camera (alt) | [OV5640](../../../../crates/chips/src/camera/ov5640) | DVP |
| power | [ETA6098](../../../../crates/chips/src/power/eta6098) | none |
| ioexp | [TCA9555](../../../../crates/chips/src/io_expander/tca9555) | I2C |
| rtc | [PCF85063A](../../../../crates/chips/src/rtc/pcf85063a) | I2C |

Other parts: W25Q128JVSI (16 MB SPI flash); WS2812B-0807 (7 addressable RGB LEDs (ring)); FSUSB42UMX (USB 2.0 switch (USB vs UART on GPIO19/20, EXIO7)); TF-07F (microSD (TF) slot, SDMMC)

## Links

- firmware to test with: [firmware.toml](firmware.toml)
- product: https://www.waveshare.com/esp32-s3-audio-board.htm
- wiki: https://docs.waveshare.com/ESP32-S3-AUDIO-Board
- schematic: https://files.waveshare.com/wiki/ESP32-S3-AUDIO-Board/ESP32-S3-AUDIO-Board_1.1.pdf
- datasheet: https://files.waveshare.com/wiki/common/ES7210-datasheet.pdf
- datasheet: https://files.waveshare.com/wiki/common/ES8311.DS.pdf
- firmware: [Waveshare demos (ESP-IDF/Arduino)](https://github.com/waveshareteam/ESP32-S3-AUDIO-Board)
- firmware: [Waveshare demo zip](https://files.waveshare.com/wiki/ESP32-S3-AUDIO-Board/ESP32-S3-AUDIO-Board-Demo.zip)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-s3-audio-board)
- firmware: [ESPHome voice assistant (community)](https://github.com/MichalZaniewicz/esphome-waveshare-esp32-s3-audio-va)
- sources: [docs.waveshare.com](https://docs.waveshare.com/ESP32-S3-AUDIO-Board/Resources-And-Documents)

## Looks

- round board dia. 58 mm on a black speaker box (dia. 46 mm grille), 43.7 mm tall plus 5.1 mm feet, clear acrylic top cover; [dimensions](https://docs.waveshare.com/ESP32-S3-AUDIO-Board#dimensions)
- inputs: BOOT button; RESET button; KEY1-KEY3 user buttons (via TCA9555 EXIO9-11); battery switch
- battery: MX1.25 2-pin 3.7 V Li-po header (battery optional); RTC backup battery header
- ports and extras: IPEX/U.FL connector for external antenna (resistor re-solder)

## Confidence

high - Schematic v1.1 read. No display and no camera on board: 18-pin FPC for an external SPI/QSPI LCD (+touch) and a 24-pin DVP camera connector; xiaozhi offers JD9853 320x172 or ST7789 240x320 LCD options (Kconfig) and OV2640/OV5640 camera autodetect, none of these ship with the board. Waveshare calls the mics a 'dual digital microphone array', but the schematic shows them biased from ES7210 MICBIAS12 and AC-coupled into MIC1/MIC2 inputs: analog MEMS. Mic part, speaker spec not given; no speaker in the package. NS4150B watts = datasheet class-D rating, not a board figure.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 3 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 3 with console checks, 0 with a golden recorded from the emulator; they reached 5 of 6 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
