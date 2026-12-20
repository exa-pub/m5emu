# MixGo Nova (元控·青春)

ESP32-S3 education board with a 1.77" 128x160 TFT LCD, an ES8374 codec and a set of sensors,
RFID, IR and keys.

Emulated as `--device mixgo-nova` ([mod.rs](mod.rs), [device.toml](device.toml)): the panel, the
ES8374, the four WS2812, BOOT, 8 MB of flash and 2 MB of quad PSRAM. Parts from the vendor page,
the Mixly MicroPython drivers and xiaozhi's board code. Firmware: [firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; 8 MB flash, 2 MB quad PSRAM (the vendor page; xiaozhi's
  config.json sets CONFIG_SPIRAM_MODE_QUAD and 8 MB flash)
- Display: 1.77" 128x160 TFT LCD (ST7735, SPI; CONFIG_LCD_ST7735_128X160 and Mixly's st7735
  driver, though xiaozhi drives it with its ST7789 driver)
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

Other parts: RC522 (13.56 MHz RFID, I2C); WS2812 x4 (RGB LEDs on IO38)

## Links

- product: https://mixly.cn/fredqian/mixgo_nova
- [xiaozhi board mixgo-nova](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/mixgo-nova)
- Mixly MicroPython board library: [mixgo_nova.py](https://github.com/mixly/Mixly_Arduino/blob/master/boards/default_src/micropython_esp32s3/origin/build/lib/mixgo_nova.py),
  [mixgo_nova_voice.py](https://github.com/mixly/Mixly_Arduino/blob/master/boards/default_src/micropython_esp32s3/origin/build/lib/mixgo_nova_voice.py)
- [datasheet (LCSC C365738)](https://atta.szlcsc.com/upload/public/pdf/source/20190124/C365738_8E1D5A7D83D8EEF54D159F3A3D06EC8D.pdf)

## Looks

- inputs: 6 buttons (BOOT IO0 and direction keys); 2 capacitive touch pads; accelerometer,
  magnetometer, 2x LTR-553ALS light and proximity; IR receive
- ports and extras: IR TX/RX, RC522 RFID, 4 Type-C expansion ports, TF slot

## Known discrepancies

- The panel's controller is taken to be an ST7735S (132 x 162 RAM, the glass at (2, 1), turned
  half round) from xiaozhi's offsets, mirrors and menuconfig name.
- The MXC6655XA, MMC5603, LTR-553ALS, IR, RFID, touch pads and the other five keys are not
  modelled.
- The amplifier is taken as always on.
- No schematic: the microphone, speaker, battery, charger and module are unverified.
- The looks are estimates.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden (recorded here); they reached 2 of 2 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 2 guesses marked in the code.
