# Alientek ATK-DNESP32S3-BOX3 (正点原子)

ESP32-S3 box with a 2.4" 320x240 TFT LCD (ST7789V2, SPI) and CHSC5432 touch; audio: ES8311 +
ES7210 + NS4150B; camera: GC0308.

Emulated as `--device atk-dnesp32s3-box3` ([device.toml](device.toml), [Wiring](#wiring)),
firmware in [firmware.toml](firmware.toml): the ST7789 on SPI (landscape), the GC0308 camera, the
ES8311 with the NS4150B, the ES7210, the AW9523B with K1, K2, the amplifier's enable, the
backlight and the LEDs, and K0 (BOOT). Parts from the vendor wiki.

## Summary

- SoC: ESP32-S3R8 on board with a Winbond 16 MB flash (product ATK-DNESP32S3B3 V1), 2 cores at
  240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: 2.4" 320x240 TFT LCD (ST7789V2, SPI); touch CHSC5432 (I2C 0x2E; maker unverified)
- Audio: ES8311 + ES7210 + NS4150B; mics: 1 x analog (vendor: 模拟麦克风); duplex full, echo
  reference board-loopback (unverified: ES7210 MIC3 as xiaozhi's AUDIO_INPUT_REFERENCE and
  BoxAudioCodec read it, no schematic read; wired in the model)
- Camera: GC0308

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| touch | [CHSC5432](../../../../crates/chips/src/touch/chsc5432) | I2C |
| camera | [GC0308](../../../../crates/chips/src/camera/gc0308) | DVP |
| ioexp | [AW9523B](../../../../crates/chips/src/io_expander/aw9523b) | I2C |
| imu | [SC7A20](../../../../crates/chips/src/motion/sc7a20) | I2C |

## Links

- product: https://www.openedv.com/docs/boards/esp32/ATK-DNESP32S3B3.html
- product: https://www.cnblogs.com/zdyz/p/20271098
- wiki: https://wiki.alientek.com/docs/Boards/IoT/DNESP32S3B3/start-guide/dnesp32s3-box3-introduction
  and its examples [touch](https://wiki.alientek.com/docs/Boards/IoT/DNESP32S3B3/example-idf/touch),
  [lcd](https://wiki.alientek.com/docs/Boards/IoT/DNESP32S3B3/example-idf/lcd),
  [recoding](https://wiki.alientek.com/docs/Boards/IoT/DNESP32S3B3/example-idf/recoding)
- [xiaozhi board alientek/atk-dnesp32s3-box3](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/alientek/atk-dnesp32s3-box3)
- [Alientek ESP-IDF examples, Baidu pan A盘](https://pan.baidu.com/s/1slfQOCkChnzDvnDPGHloVA?pwd=fbcw)

## Looks

- keys: K0 (GPIO 0, BOOT), K1 and K2 on AW9523B P0.0/P0.1, RESET; red and blue LEDs on the
  AW9523B; SC7A20H accelerometer (Silan)
- ports: 2x PH2.0 (5 V, UART/I2C/GPIO), 22-GPIO header (Pmod-style), CA-C03 antenna

## Known discrepancies

- The backlight is taken to light while the AW9523B's P1.0 is low (the image only writes 0
  there).
- The camera's XCLK is not connected.
- The CHSC5432 touch panel and the SC7A20, which the image does not use, are not modelled.
- Whether there is a battery is unclear (charger lines in the code, the vendor lists USB supply
  only); the speaker's rating is unverified.

## Wiring

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden (recorded here); they reached 5 of 6 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
