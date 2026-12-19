# RaspiAudio MangaCast

ESP32 board with a 1.3" 128x64 OLED (SH1106, I2C) display; audio: PCM5102A (per review; vendor page says only "32 bit 384 kHz DAC").

Research records: `raspiaudio-mangacast` (fit poor). Emulated as `--device mangacast` ([mod.rs](mod.rs), [device.toml](device.toml)): the
SH1106 OLED, the I2S DAC and microphone, the DAC mute, the encoder with its push and the WS2812.
Proven with RaspiAudio's ESPHome image (its "Playing" screen with the volume bar).

Known discrepancies: the DAC is taken to be a PCM5102A (RaspiAudio names none); the microphone is
a generic part; the IR receiver and the standby key are not modelled.

## Summary

- SoC: ESP32 (D0WD class, dual-core LX6), in ESP32-WROVER-B, 2 cores at 240 MHz; 4 MB flash, 8 MB quad PSRAM
- Display: 1.3" 128x64 OLED (SH1106, I2C)
- Audio: PCM5102A (per review; vendor page says only "32 bit 384 kHz DAC"); mics: ? x I2S; duplex half, echo reference none

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32](../../../../crates/soc/esp32) |  |
| codec | [PCM5102A](../../../../crates/chips/src/audio/pcm5102a) | I2S |
| mic | [I2S mic (part not named)](../../../../crates/chips/src/audio/i2s_mic) | I2S |
| display | [SH1106](../../../../crates/chips/src/display/sh1106) | I2C |

Other parts: RGB LED (status)

## Links

- product: https://raspiaudio.com/product/mncast/
- firmware: [RASPIAUDIO esphomeMangaCast](https://github.com/RASPIAUDIO/esphomeMangaCast)
- firmware: [RaspiAudio USB loader (web)](https://apps.raspiaudio.com)
- firmware: [Muse_library (Arduino)](https://github.com/RASPIAUDIO/Muse_library)
- firmware: [Squeezelite-ESP32 (preloaded)](https://github.com/RASPIAUDIO/squeezelite-esp32)
- sources: [squeezeesp32.blogspot.com](https://squeezeesp32.blogspot.com/2022/10/review-esp-muse-mn-cast-raspiaudio.html)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- inputs: rotary encoder with push; ON/OFF (standby) button; IR receiver
- ports and extras: mini-TOSLINK optical out, 3.5 mm line out, SD slot

## Confidence

medium - The vendor product is "Muse MnCast" (Manganese Cast); matched to the "MangaCast" YAML by the SH1106 128x64 OLED, encoder and pins (name match not stated by the vendor). WROVER-B, 8 MB PSRAM, 4 MB flash and PCM5102A come from a 2022 third-party review; vendor page states none of them.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 0 with console checks, 1 with a golden recorded from the emulator; they reached 1 of 3 modelled parts, not i2s_mic, pcm5102a ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
