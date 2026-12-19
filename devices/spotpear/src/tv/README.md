# Spotpear "TV"

ESP32-S3 board with a 3.5" 480x320 TFT LCD (ST7796S, SPI) display; audio: ES8311 + ES7210 + NS4150B; camera: GC0308 (0.3 MP) or OV5640 (5 MP) per Spotpear wiki.

Research records: `spotpear-tv` (fit ideal). Emulated as `--device spotpear-tv`
([mod.rs](mod.rs), [device.toml](device.toml)): the landscape ST7796S, GT911, ES8311 with the
NS4150B on GPIO 43, ES7210, OV5640 and BOOT. Proven with Spotpear's factory firmware
`ESP32S3-MAX35-TV-EN.bin` (a xiaozhi build): it finds the touch panel and the camera and boots
to its WiFi configuration screen; touches reach the firmware.

Known discrepancies: the microSD is on the SoC's SDMMC host, which is a stub with an empty slot;
the camera is taken to be the OV5640 of the 5 MP SKU (the factory image resets the board
without a 16-bit-register sensor); the GT911 is taken to answer at 0x5D; the glass's mounting
(a quarter turn and half a turn from the controller's RAM) is inferred from the factory
picture; the WS2812B and the battery ADC are not modelled; the factory image restarts once
after its first power-on, as it does by itself.

## Summary

- SoC: ESP32-S3R8, 2 cores at 240 MHz; 16 MB flash, 8 MB octal (in-package) PSRAM
- Display: 3.5" 480x320 TFT LCD (ST7796S, SPI); touch GT911 (Goodix) per Spotpear wiki datasheet link; on an 8-pin CTP connector
- Audio: ES8311 + ES7210 + NS4150B; mics: 2 x AOS3729A-T42; duplex full, echo reference board-loopback (ES7210 MIC3 from the codec's output, per the schematic; wired in the model)
- Camera: GC0308 (0.3 MP) or OV5640 (5 MP) per Spotpear wiki

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| mic | [AOS3729A-T42](../../../../crates/chips/src/audio/aos3729a_t42) | analog |
| display | [ST7796](../../../../crates/chips/src/display/st7796) | SPI |
| touch | [GT911](../../../../crates/chips/src/touch/gt911) | I2C |
| camera | [GC0308](../../../../crates/chips/src/camera/gc0308) | DVP |
| camera (alt) | [OV5640](../../../../crates/chips/src/camera/ov5640) | DVP |
| power | [MP2636](../../../../crates/chips/src/power/mp2636) | none |

Other parts: W25Q128 (16 MB SPI flash); SAM8108 (power on/off controller (power key)); WS2812B (RGB LED); TF slot (SPI) (storage); XC6206 2.8 V / 1.5 V (camera rails); header (offline wake-word module header (唤醒词模块))

## Links

- product: https://spotpear.com/shop/ESP32-S3-3.5-inch-LCD-TV-Display-Deepseek.html
- wiki: https://spotpear.com/wiki/ESP32-S3-3.5-inch-LCD-TV-Display-Deepseek.html
- schematic: https://cdn.static.spotpear.com/uploads/picture/learn/ESP32/ESP32S3-MAX35-Only-Board/ESP32S3-3.5inch-AI-1.pdf
- datasheet: https://cdn.static.spotpear.com/uploads/picture/learn/ESP32/ESP32S3-MAX35-Only-Board/ST7796S_Datasheet.pdf
- datasheet: https://cdn.static.spotpear.com/uploads/picture/learn/ESP32/ESP32S3-MAX35-Only-Board/GT911_Datasheet.pdf
- firmware: [Spotpear factory firmware ESP32S3-MAX35-TV-EN.bin (closed) and xiaozhi 3.0.0 source, menuconfig 'Spotpear ESP32-S3-3.5-LCD-cam'](https://spotpear.com/wiki/ESP32-S3-3.5-inch-LCD-TV-Display-Deepseek.html)
- firmware: [ESPHome YAML (RealDeco, under development)](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Under_Development/Modular/SENDSPIN/Spotpear_TV.yaml)
- sources: [xiaozhi-esphome: HW/spotpear-tv_hw.yaml](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Under_Development/Modular/HW/spotpear-tv_hw.yaml)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- "mini TV box" shell with 3.5" LCD, camera, SD slot, USB-C, one button (wake, boot, Wi-Fi setup) and power control; two SKUs -TV-W and -TV-B (white and black, estimate from the suffix); dimensions only as an image on the [shop page](https://spotpear.com/shop/ESP32-S3-3.5-inch-LCD-TV-Display-Deepseek.html)
- inputs: BOOT key ('4-B button': wake, interrupt, flash, Wi-Fi setup); power key; capacitive touch (touch version)
- battery: LiPo connector (capacity not published)

## Confidence

high - Product identified: Spotpear 'ESP32-S3 3.5inch LCD TV Display' (ESP32S3-MAX35-TV), a mini TV-box enclosure. Chips read from Spotpear's schematic; every pin in RealDeco's YAML matches it. GT911 and ST7796S only from the wiki's datasheet links (not printed on the schematic). Mic maker, speaker spec and battery capacity unknown. Not in upstream xiaozhi at the census commit (Spotpear ships its own xiaozhi build).

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 0 with console checks, 1 with a golden recorded from the emulator; they reached 5 of 5 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 3 unit tests.
- E1: 1 guess marked in the code.
