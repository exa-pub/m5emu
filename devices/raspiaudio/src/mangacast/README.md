# RaspiAudio MangaCast

ESP32 network audio player with a 1.3" 128x64 OLED (SH1106, I2C), a rotary encoder and optical
and line outputs. RaspiAudio sells it as "Muse MnCast" (Manganese Cast); it is matched to the
"MangaCast" ESPHome YAML by the OLED, the encoder and the pins (the vendor does not state the
name match).

Emulated as `--device mangacast` ([mod.rs](mod.rs), [device.toml](device.toml)): the SH1106 OLED,
the I2S DAC and microphone, the DAC mute, the encoder with its push and the WS2812. Firmware:
[firmware.toml](firmware.toml).

## Summary

- SoC: ESP32 (D0WD class, dual-core LX6), in ESP32-WROVER-B, 2 cores at 240 MHz; 4 MB flash, 8 MB
  quad PSRAM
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
- firmware: [esphomeMangaCast](https://github.com/RASPIAUDIO/esphomeMangaCast),
  [USB loader (web)](https://apps.raspiaudio.com),
  [Muse_library (Arduino)](https://github.com/RASPIAUDIO/Muse_library),
  [Squeezelite-ESP32 (preloaded)](https://github.com/RASPIAUDIO/squeezelite-esp32)
- [2022 review](https://squeezeesp32.blogspot.com/2022/10/review-esp-muse-mn-cast-raspiaudio.html)

## Looks

- inputs: rotary encoder with push; ON/OFF (standby) button; IR receiver
- ports: mini-TOSLINK optical out, 3.5 mm line out, SD slot

## Known discrepancies

- The DAC is taken to be a PCM5102A (RaspiAudio names none). It, the WROVER-B, the 8 MB PSRAM and
  the 4 MB flash come from a 2022 third-party review; the vendor page states none of them.
- The microphone is a generic part.
- The IR receiver and the standby key are not modelled.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 0 with console checks, 1 with a golden (recorded here); they reached 1 of 3 modelled parts, not i2s_mic, pcm5102a ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
