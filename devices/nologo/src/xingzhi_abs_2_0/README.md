# Nologo Xingzhi ABS 2.0 (无名科技星智)

ESP32-S3 board with a 1.54" 240x240 TFT LCD (ST7789, SPI) display; audio: ES8311.

Research records: `nologo-xingzhi-abs-2.0` (fit good). Emulated as `--device xingzhi-abs-2.0` ([mod.rs](mod.rs), [device.toml](device.toml)): the
ST7789, the ES8311 with its amplifier enable, the microSD card on SPI, the vibration motor, the
BOOT, volume and power keys, USB presence on GPIO 1. Proven with xiaozhi v2.6.0
(`nologo-xingzhi-abs-2.0`): it mounts the card, starts on the 4G module and waits for it
("Detecting module"); a double click of BOOT buzzes the motor, switches to Wi-Fi and reboots into
the Wi-Fi configuration screen, which plays its prompt.

Known discrepancies: the ML307R has no model (the 4G build waits for it forever); the board is
taken to be on USB (GPIO 1 reads 2.5 V, a guess within the firmware's window; the power latch on
GPIO 47 does not switch it off); the battery ADC is not modelled; the amplifier is not named; the
case's size and the keys' places are estimated.

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; flash size unknown, PSRAM unknown. config.json has empty sdkconfig_append, so xiaozhi defaults apply (16 MB flash, octal PSRAM); sizes and module not confirmed by the vendor.
- Display: 1.54" 240x240 TFT LCD (ST7789, SPI)
- Audio: ES8311; mics: 1 x analog MEMS; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| modem | [ML307](../../../../crates/chips/src/radio/ml307) | UART (AT) |

Other parts: microSD slot (TF card on SPI2 (CS46, CLK38, MOSI/CMD40, MISO/D0 39)); vibration motor (haptic on GPIO3)

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- product: https://www.nologo.tech/product/esp32/esp32s3/esp32s3xingzhicube2.0/
- firmware: [xiaozhi board nologo/xingzhi-abs-2.0](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/nologo/xingzhi-abs-2.0)
- sources: [xiaozhi-esp32: codecs/es8311_audio_codec.h](https://github.com/78/xiaozhi-esp32/blob/main/main/audio/codecs/es8311_audio_codec.h), [xiaozhi-esp32: xingzhi-abs-2.0/README.md](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/nologo/xingzhi-abs-2.0/README.md)

## Looks

- inputs: BOOT button (GPIO0); volume+ (GPIO45); volume- (GPIO2); power key (GPIO48 sense); vibration motor (GPIO3) for haptic feedback
- battery: LiPo; battery voltage on ADC1_CH6 (GPIO7), USB-in sense on ADC1_CH0 (GPIO1)

## Confidence

low - Board code and the upstream README only (README: 1.54" 240x240 LCD, ML307R 4G, SD slot, physical keys, ABS case). No schematic or listing found; Nologo's site has an 'ESP32S3 星智CUBE 2.0' page with no specs (may or may not be this product). SoC module, memory sizes, mic, amp, charger unverified.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 0 with console checks, 1 with a golden recorded from the emulator; they reached 3 of 4 modelled parts, not ml307 ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 2 guesses marked in the code.
