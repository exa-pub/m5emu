# RaspiAudio Muse Luxe

ESP32 portable speaker without a display: an ES8388 codec, two 52 mm 4 ohm speakers, an 18650
battery. No schematic is published.

Emulated as `--device muse-luxe` ([mod.rs](mod.rs), [device.toml](device.toml)): ES8388, IP5306,
the amplifier mute on GPIO 21, WS2812 and the Play, Volume + and Volume - keys. Firmware:
[firmware.toml](firmware.toml).

## Summary

- SoC: ESP32, in ESP32-WROVER (variant not stated), 2 cores at 240 MHz; 4 MB flash, 8 MB quad
  PSRAM
- Display: none
- Audio: ES8388; mics: 1 x unnamed; duplex full, echo reference software-only

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32](../../../../crates/soc/esp32) |  |
| codec | [ES8388](../../../../crates/chips/src/audio/es8388) | I2C + I2S |
| power | [IP5306](../../../../crates/chips/src/power/ip5306) | I2C or none |

Other parts: WS2812 (RGB LED)

## Links

- product: https://raspiaudio.com/product/esp-muse-luxe/
- firmware: [esphomeLuxe (Music Assistant + Assist)](https://github.com/RASPIAUDIO/esphomeLuxe),
  [USB loader (web)](https://apps.raspiaudio.com),
  [Muse_library (Arduino)](https://github.com/RASPIAUDIO/Muse_library),
  [unified firmware thread](https://forum.raspiaudio.com/t/new-firmware-unified-firmware-for-our-muse-luxe/1525)
- [Home Assistant community thread](https://community.home-assistant.io/t/media-player-tts-voice-assist-speaker/726872)

## Looks

- 23 x 8 x 6 cm, 560 g ([product](https://raspiaudio.com/product/esp-muse-luxe/))
- inputs: Volume -, Play, Volume + keys; 3.5 mm insertion detect; rear power switch
- ports: USB-C (charge), 3.5 mm TRRS (labelled AUX), microSD, Grove; WS2812 lighting
- battery: 18650 protected Li-ion, 2000 mAh

## Known discrepancies

- The amplifier is taken to follow the ES8388's OUT1; its part and the microphone's are unknown.
- The headphone detect, the microSD slot, the Grove port and the battery ADC are not modelled.
- Flash: the vendor's ESPHome image is 4 MB; the product page says "8Mb" (ambiguous; v2 may
  have more).
- The battery manager is named IP5306 in the firmware, IP5603 on the page.
- The looks are estimated (no drawing is published).

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 0 with a golden (recorded here); they reached 2 of 2 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 1 guess marked in the code.
