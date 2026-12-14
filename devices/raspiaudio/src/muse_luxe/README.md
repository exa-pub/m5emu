# RaspiAudio Muse Luxe

ESP32 board without a display; audio: ES8388.

Research records: `raspiaudio-muse-luxe` (fit poor). Not emulated yet.

## Summary

- SoC: ESP32, in ESP32-WROVER (variant not stated), 2 cores at 240 MHz; 4 MB flash, 8 MB quad PSRAM
- Display: none
- Audio: ES8388; mics: 1 x unnamed; duplex full, echo reference software-only

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32](../../../../crates/chips/src/soc/esp32) |  |
| codec | [ES8388](../../../../crates/chips/src/audio/es8388) | I2C + I2S |
| power | [IP5306](../../../../crates/chips/src/power/ip5306) | I2C or none |

Other parts: WS2812 (RGB LED)

## Links

- product: https://raspiaudio.com/product/esp-muse-luxe/
- firmware: [RASPIAUDIO esphomeLuxe (Music Assistant + Assist)](https://github.com/RASPIAUDIO/esphomeLuxe)
- firmware: [RaspiAudio USB loader (web)](https://apps.raspiaudio.com)
- firmware: [Muse_library (Arduino)](https://github.com/RASPIAUDIO/Muse_library)
- firmware: [Unified firmware thread](https://forum.raspiaudio.com/t/new-firmware-unified-firmware-for-our-muse-luxe/1525)
- sources: [community.home-assistant.io](https://community.home-assistant.io/t/media-player-tts-voice-assist-speaker/726872)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- 23 x 8 x 6 cm, 560 g; two 52 mm 4 ohm speakers; buttons Vol-, Play, Vol+; rear power switch ([product](https://raspiaudio.com/product/esp-muse-luxe/))
- ports: USB-C (charge), 3.5 mm TRRS (labelled AUX), microSD, Grove; WS2812 lighting
- inputs: Volume -, Play, Volume + buttons; 3.5 mm insertion detect; rear power switch
- battery: 18650 protected Li-ion, 2000 mAh
- ports and extras: Grove port, microSD, 3.5 mm TRRS

## Confidence

medium - Flash: vendor ESPHome image is 4 MB; product page says "8Mb" (ambiguous, v2 may have more). Battery manager named IP5306 in firmware, IP5603 on the page. Amp part and mic part unknown. No schematic published.
