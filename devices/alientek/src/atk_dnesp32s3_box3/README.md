# Alientek ATK-DNESP32S3-BOX3 (正点原子)

ESP32-S3 board with a 2.4" 320x240 TFT LCD (ST7789V2, SPI) display; audio: ES8311 + ES7210 + NS4150B; camera: GC0308.

Research records: `alientek-atk-dnesp32s3-box3` (fit ideal). Emulated as `--device atk-dnesp32s3-box3` ([mod.rs](mod.rs), [device.toml](device.toml)):
the ST7789 on SPI (landscape), the GC0308 camera, the ES8311 with the NS4150B, the ES7210, the
AW9523B with K1, K2, the amplifier's enable, the backlight and the LEDs, and K0 (BOOT). Proven
with xiaozhi v2.6.0 (Wi-Fi setup screen; K0 starts the audio test).

Known discrepancies: the backlight is taken to light while the AW9523B's P1.0 is low (the image
only writes 0 there); the camera's XCLK is not connected; the CHSC5432 touch panel and the SC7A20,
which the image does not use, are not modelled.

## Summary

- SoC: ESP32-S3R8, in none: chip-on-board ESP32-S3R8 with Winbond 16 MB flash (product ATK-DNESP32S3B3 V1), 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: 2.4" 320x240 TFT LCD (ST7789V2, SPI); touch CHSC5432 (I2C 0x2E; maker unverified)
- Audio: ES8311 + ES7210 + NS4150B; mics: 1 x analog (vendor: 模拟麦克风); duplex full, echo reference board-loopback (unverified: ES7210 MIC3 as xiaozhi's AUDIO_INPUT_REFERENCE and BoxAudioCodec read it, no schematic read; wired in the model)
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
- wiki: https://wiki.alientek.com/docs/Boards/IoT/DNESP32S3B3/example-idf/touch
- wiki: https://wiki.alientek.com/docs/Boards/IoT/DNESP32S3B3/example-idf/lcd
- firmware: [xiaozhi-esp32 board config alientek/atk-dnesp32s3-box3](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/alientek/atk-dnesp32s3-box3)
- firmware: [Alientek BOX3 examples (ESP-IDF), Baidu pan A盘](https://pan.baidu.com/s/1slfQOCkChnzDvnDPGHloVA?pwd=fbcw)
- sources: [wiki.alientek.com](https://wiki.alientek.com/docs/Boards/IoT/DNESP32S3B3/example-idf/recoding)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- inputs: buttons: K0 (GPIO0/BOOT), K1 and K2 on AW9523B P0.0/P0.1, RESET; touch: capacitive touch panel (CHSC5432); imu: SC7A20H 3-axis accelerometer (Silan); other: red/blue LED on AW9523B
- ports and extras: 2x PH2.0 (5 V, UART/I2C/GPIO), 22-GPIO header (Pmod-style), CA-C03 antenna

## Confidence

high - Vendor wiki lists SoC, flash, codecs, mic, amp, expander, accelerometer, LCD/touch and camera. Battery presence unclear (charger lines in code, vendor lists USB supply only); touch IC maker and speaker rating unverified.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden recorded from the emulator; they reached 5 of 6 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
