# LILYGO T-Deck

`t-deck`: an ESP32-S3 (16 MB flash, 8 MB PSRAM) in a BlackBerry-style case: a 2.8" 320 × 240
ST7789 under a GT911, a 35-key keyboard read through an ESP32-C3, a trackball, an ES7210
microphone ADC, a MAX98357A amplifier, an SX1262 LoRa radio and a microSD slot.

- Product page: <https://lilygo.cc/products/t-deck>
- Description and looks: [device.toml](device.toml); official firmware: [firmware.toml](firmware.toml)
- Parts on pins and wiring: [mod.rs](mod.rs) (from LILYGO's `examples/UnitTest/utilities.h`)

Emulated: the factory firmware (20261103) finds the SX1262 and draws its touch navigation guide;
the UnitTest (251113) finds the GT911, the SX1262 and the SD card, takes keys typed on the
keyboard and moves its pointer with the trackball. Models of this board's parts: the keyboard at
the protocol of LILYGO's C3 firmware ([t_keyboard](../../../../crates/chips/src/io_expander/t_keyboard)),
the SX1262 as a stub that is found and sends nothing ([sx1262](../../../../crates/chips/src/radio/sx1262)).
Not modelled: the backlight driver's 16-step pulse dimming (lit while GPIO42 is high), the
T-Deck Plus's GPS.

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) | |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| touch | [GT911](../../../../crates/chips/src/touch/gt911) | I2C 0x5D |
| keyboard | ESP32-C3, [T-Keyboard protocol](../../../../crates/chips/src/io_expander/t_keyboard) | I2C 0x55 |
| mic ADC | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C 0x40 + I2S |
| amp | [MAX98357A](../../../../crates/chips/src/audio/max98357a) | I2S |
| radio | [SX1262](../../../../crates/chips/src/radio/sx1262) (stub) | SPI |
| storage | [microSD](../../../../crates/chips/src/storage/sdcard) | SPI |

## Links

- [Xinyuan-LilyGO/T-Deck](https://github.com/Xinyuan-LilyGO/T-Deck): examples, schematic, firmware
- [Keyboard_ESP32C3](https://github.com/Xinyuan-LilyGO/T-Deck/blob/master/examples/Keyboard_ESP32C3/Keyboard_ESP32C3.ino)
- [Meshtastic](https://meshtastic.org/) runs on it (not an official LILYGO image)

## Looks

Dark grey, about 100 × 82 mm (approximate): the glass in landscape at the top, the trackball
under it, the keyboard below; USB-C and microSD on the sides.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 2 with a golden recorded from the emulator; they reached 7 of 7 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 3 unit tests.
