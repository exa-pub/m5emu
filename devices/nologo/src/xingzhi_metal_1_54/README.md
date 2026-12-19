# Nologo Xingzhi Metal 1.54-inch Wi-Fi (无名科技星智)

ESP32-S3 board with a 1.54" 240x240 TFT LCD (ST7789, SPI) display; audio: ES8311.

Research records: `nologo-xingzhi-metal-1.54-wifi` (fit good). Emulated as `--device xingzhi-metal-1.54` ([mod.rs](mod.rs), [device.toml](device.toml)): the
ST7789, the ES8311 with its amplifier enable, the CST816D with the three touch keys below the
glass (reported as touches at (60, 600), (40, 600), (20, 600), as xiaozhi's `cst816x.cc` reads
them), the BOOT and power keys, USB presence on GPIO 1. Proven with xiaozhi v2.6.0
(`nologo-xingzhi-metal-1.54-wifi`): it boots to the Wi-Fi configuration screen and plays its
prompt; the vol+ touch key raises the volume ("Volume 80").

Known discrepancies: the board is taken to be on USB (GPIO 1 reads 2.5 V, a guess within the
firmware's window; the power latch on GPIO 48 does not switch it off); the battery ADC is not
modelled; the amplifier is not named; the case's size and the keys' places are estimated (no
dimensions or drawing are published).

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
| touch | [CST816](../../../../crates/chips/src/touch/cst816) | I2C |

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- product: https://www.nologo.tech/product/intelligence/ai_chatbot/xiaozhi_cnc/xiaozhi_cnc.html
- firmware: [xiaozhi board nologo/xingzhi-metal-1.54-wifi](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/nologo/xingzhi-metal-1.54-wifi)
- sources: [xiaozhi-esp32: codecs/es8311_audio_codec.h](https://github.com/78/xiaozhi-esp32/blob/main/main/audio/codecs/es8311_audio_codec.h), [xiaozhi-esp32: xingzhi-metal-1.54-wifi/README.md](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/nologo/xingzhi-metal-1.54-wifi/README.md)

## Looks

- case: aluminium alloy ("铝合金款"); buttons: power, volume+, volume-, BOOT (short press talk, hold 5 s toggles Wi-Fi/4G) ([product](https://www.nologo.tech/product/intelligence/ai_chatbot/xiaozhi_cnc/xiaozhi_cnc.html)); dimensions and port side not published
- inputs: BOOT button (GPIO0); power key (GPIO47 sense); three touch keys (left vol-, centre talk, right vol+) via CST816 at I2C 0x15 (SDA41/SCL42)
- battery: LiPo; battery voltage on ADC1_CH6 (GPIO7), USB-in sense on ADC1_CH0 (GPIO1)

## Confidence

low - Board code and upstream README only (README: upgrade of the 1.54 molded version, CST816 touch replaces physical keys, aluminium case). Nologo's CNC guide for '星智 AI 铝合金款' describes Wi-Fi AND 4G modes (Boot long-press 5 s), while this upstream folder is Wi-Fi only (WifiBoard, no ML307 pins): there may be a 4G metal SKU with other firmware. SoC module, memory sizes, mic, amp, charger unverified.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 0 with console checks, 1 with a golden recorded from the emulator; they reached 3 of 3 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 3 unit tests.
- E1: 2 guesses marked in the code.
