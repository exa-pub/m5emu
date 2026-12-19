# MixGo Nova (元控·青春)

ESP32-S3 board with a 1.77" 128x160 TFT LCD (ST7735, SPI) display; audio: ES8374.

Research records: `mixgo-nova` (fit poor). Emulated as `--device mixgo-nova` ([mod.rs](mod.rs), [device.toml](device.toml)): the 128 x 160
panel, the ES8374, the four WS2812, BOOT, 8 MB of flash and 2 MB of quad PSRAM. Proven with
xiaozhi v2.6.0 (`mixgo-nova`): it boots to the Wi-Fi configuration screen and plays its prompt;
BOOT starts the audio test.

Known discrepancies: the panel's controller is taken to be an ST7735S (132 x 162 RAM, the glass
at (2, 1), turned half round) from xiaozhi's offsets, mirrors and menuconfig name; the
MXC6655XA, MMC5603, LTR-553ALS, IR, RFID, touch pads and the other five keys are not modelled;
the amplifier is taken as always on; the looks are estimates.

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; 8 MB flash, 2 MB quad PSRAM. vendor page: 8 MB flash, 2 MB PSRAM; xiaozhi config.json sets CONFIG_SPIRAM_MODE_QUAD and 8 MB flash
- Display: 1.77" 128x160 TFT LCD (ST7735, SPI)
- Audio: ES8374; mics: 1 x unnamed; duplex full, echo reference software-only

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8374](../../../../crates/chips/src/audio/es8374) | I2C + I2S |
| display | [ST7735](../../../../crates/chips/src/display/st7735s) | SPI |
| imu | [MXC6655XA](../../../../crates/chips/src/motion/mxc6655xa) | I2C |
| imu | [MMC5603](../../../../crates/chips/src/motion/mmc5603) | I2C |
| sensor | [LTR-553ALS](../../../../crates/chips/src/sensor/ltr553) | I2C |
| sensor | [HP203B](../../../../crates/chips/src/sensor/hp203b) | I2C |
| sensor | [AHT20](../../../../crates/chips/src/sensor/aht20) | I2C |
| sensor (alt) | [SHTC3](../../../../crates/chips/src/sensor/shtc3) | I2C |

Other parts: RC522 (I2C) (13.56 MHz RFID); WS2812 x4 (RGB LEDs on IO38)

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- product: https://mixly.cn/fredqian/mixgo_nova
- firmware: [xiaozhi board mixgo-nova](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/mixgo-nova)
- firmware: [Mixly MicroPython board library (mixgo_nova.py)](https://github.com/mixly/Mixly_Arduino/tree/master/boards/default_src/micropython_esp32s3/origin/build/lib)
- sources: [Mixly_Arduino: lib/mixgo_nova.py](https://github.com/mixly/Mixly_Arduino/blob/master/boards/default_src/micropython_esp32s3/origin/build/lib/mixgo_nova.py), [Mixly_Arduino: lib/mixgo_nova_voice.py](https://github.com/mixly/Mixly_Arduino/blob/master/boards/default_src/micropython_esp32s3/origin/build/lib/mixgo_nova_voice.py), [atta.szlcsc.com](https://atta.szlcsc.com/upload/public/pdf/source/20190124/C365738_8E1D5A7D83D8EEF54D159F3A3D06EC8D.pdf)

## Looks

- inputs: 6 buttons (BOOT IO0 + direction keys); 2 capacitive touch pads; MXC6655XA accelerometer; MMC5603 magnetometer; 2x LTR-553ALS light/proximity; IR receive
- ports and extras: IR TX/RX, RC522 RFID, 4 Type-C expansion ports, TF slot

## Confidence

medium - Vendor page confirms 8 MB flash / 2 MB PSRAM, 1.77" 128x160 LCD and the sensor set; parts come from the Mixly MicroPython drivers and xiaozhi code. No schematic: mic part, speaker, battery/charger and module unverified. Census display hint 'ST7789' is the driver used; the panel controller is ST7735 (CONFIG_LCD_ST7735_128X160, Mixly st7735 driver).

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden recorded from the emulator; they reached 2 of 2 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 2 guesses marked in the code.
