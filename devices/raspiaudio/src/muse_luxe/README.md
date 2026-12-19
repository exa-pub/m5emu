# RaspiAudio Muse Luxe

ESP32 board without a display; audio: ES8388.

Research records: `raspiaudio-muse-luxe` (fit poor). Emulated as `--device muse-luxe`
([mod.rs](mod.rs), [device.toml](device.toml)): ES8388, IP5306, the amplifier mute on GPIO 21,
WS2812 and the Play, Volume + and Volume - keys. Proven with RaspiAudio's ESPHome image
`luxe.bin`: it sets up the codec and the battery manager, lights the LED, and its Play key reaches
the media player.

Known discrepancies: the amplifier is taken to follow the ES8388's OUT1; the headphone detect, the
microSD slot, the Grove port and the battery ADC are not modelled; the looks are estimated (no
drawing is published).

## Summary

- SoC: ESP32, in ESP32-WROVER (variant not stated), 2 cores at 240 MHz; 4 MB flash, 8 MB quad PSRAM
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

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 0 with a golden recorded from the emulator; they reached 2 of 2 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 1 guess marked in the code.
