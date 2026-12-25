# XU316

XMOS voice DSP / co-processor, I2S + I2C/SPI.

## For the model

- XMOS xcore.ai running voice firmware (AEC, NS, beamforming): the ESP32 gets processed audio over
  I2S and controls it over I2C. m5emu: [mod.rs](mod.rs) models the I2C control port (DFU version,
  configuration values, speaker and microphone mute) and passes the audio through at 0 dB (a guess
  for the processing). The SPI control of the Satellite1 XMOS firmware is modelled from its host
  driver ([Satellite1-ESPHome `satellite1.cpp` at 32b6ec9d](https://github.com/FutureProofHomes/Satellite1-ESPHome/blob/32b6ec9dcb9d8d262a0f587f382fa5cb6403fe85/esphome/components/satellite1/satellite1.cpp)): status frames, protocol version 11h,
  DFU version and flash serial, GPIO ports.
- The ESP32 gets no echo reference: both I2S slots carry the microphones after the XMOS's echo
  canceller, whose reference is the ESP32's own playback (slot 0 after AGC, slot 1 after noise
  suppression; [voice-kit-xmos-firmware v1.3.1 `main.c` L122-L217](https://github.com/esphome/voice-kit-xmos-firmware/blob/1a1df7c2b3e578431b1550a8defe8ae2c8b54d93/src/ffva/src/main.c#L122-L217),
  [Satellite1-XMOS v1.1.0 `main.c` L54-L244](https://github.com/FutureProofHomes/Satellite1-XMOS/blob/758ebcc14380ce9b51e0edf817ea7a983771f5ea/satellite-xmos-firmware/src/main.c#L54-L244)).
  Boards put it with `loopback = false`.
- I2C address 0x42 ([ReSpeaker Lite example](https://github.com/respeaker/ReSpeaker_Lite/blob/2ad81e22e773d1680793acdb3e14bb108d7566cb/xiao_esp32s3_arduino_examples/xiao_i2c_get_register_value/xiao_i2c_get_register_value.ino#L3), [ESPHome voice_kit](https://github.com/esphome/home-assistant-voice-pe/blob/a0e98ab0359a3c788ee96d0fff6289c5c095547c/esphome/components/voice_kit/__init__.py#L131)).
- Read: write [resid, cmd, n+1], then read n+1 bytes, the first being a status byte ([ReSpeaker
  Lite](https://github.com/respeaker/ReSpeaker_Lite/blob/2ad81e22e773d1680793acdb3e14bb108d7566cb/xiao_esp32s3_arduino_examples/xiao_i2c_get_register_value/xiao_i2c_get_register_value.ino#L10-L24)); read commands set bit 7. Resource 240 = DFU controller (GETVERSION cmd 88), 241 =
  configuration ([voice_kit.h](https://github.com/esphome/home-assistant-voice-pe/blob/a0e98ab0359a3c788ee96d0fff6289c5c095547c/esphome/components/voice_kit/voice_kit.h#L12-L22), [L112](https://github.com/esphome/home-assistant-voice-pe/blob/a0e98ab0359a3c788ee96d0fff6289c5c095547c/esphome/components/voice_kit/voice_kit.h#L112)).
- Home Assistant Voice PE resets it from GPIO4 and updates its firmware over I2C DFU
  ([home-assistant-voice.yaml](https://github.com/esphome/home-assistant-voice-pe/blob/a0e98ab0359a3c788ee96d0fff6289c5c095547c/home-assistant-voice.yaml#L1739-L1745)) in blocks of up to 128 bytes ([voice_kit.h](https://github.com/esphome/home-assistant-voice-pe/blob/a0e98ab0359a3c788ee96d0fff6289c5c095547c/esphome/components/voice_kit/voice_kit.h#L22)).

## Known discrepancies

- The noise suppression and AGC are a fixed level (the host's, with an analog microphone's noise); the 40 ms microphone delay of the Voice PE's
  pipeline is not modelled.
- Satellite1: the XMOS holds each 16 kHz sample for three 48 kHz frames; the model sends sound
  resampled to 48 kHz (the ESP32 keeps every third frame either way).
- Voice PE: the DAC takes the ESP32's data line itself; the model plays it through the XMOS's
  path, which passes it unchanged.

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: 3 proofs reached it (3 with console checks, 0 with a golden picture) on 3 devices, of 3 on devices that carry it ([coverage](../../../../../docs/coverage.json)).
- E3: 4 unit tests here; not reviewed whether their expected values come from the datasheet or from the model.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 3 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- [xcore.ai product page (XMOS)](https://www.xmos.com/xcore-ai)

## Reference drivers

- [ESPHome voice_kit component](https://github.com/esphome/home-assistant-voice-pe/blob/a0e98ab0359a3c788ee96d0fff6289c5c095547c/esphome/components/voice_kit/voice_kit.cpp) (Voice PE)
- [respeaker/ReSpeaker_Lite examples](https://github.com/respeaker/ReSpeaker_Lite/blob/2ad81e22e773d1680793acdb3e14bb108d7566cb/xiao_esp32s3_arduino_examples)
