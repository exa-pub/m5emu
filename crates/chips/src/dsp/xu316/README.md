# XU316

XMOS voice DSP / co-processor, I2S + I2C/SPI.

## For the model

- XMOS xcore.ai running voice firmware (AEC, NS, beamforming): the ESP32 gets processed audio over I2S and controls it over I2C. m5emu: [mod.rs](mod.rs) models the I2C control port (DFU version, configuration values, speaker and microphone mute) and passes the audio through at 0 dB (a guess for the processing). The SPI control of the Satellite1 XMOS firmware is modelled from its host driver ([Satellite1-ESPHome `satellite1.cpp` at 32b6ec9d](https://github.com/FutureProofHomes/Satellite1-ESPHome/blob/32b6ec9dcb9d8d262a0f587f382fa5cb6403fe85/esphome/components/satellite1/satellite1.cpp)): status frames, protocol version 11h, DFU version and flash serial, GPIO ports.
- I2C address 0x42 ([ReSpeaker Lite example](https://github.com/respeaker/ReSpeaker_Lite/blob/2ad81e22e773d1680793acdb3e14bb108d7566cb/xiao_esp32s3_arduino_examples/xiao_i2c_get_register_value/xiao_i2c_get_register_value.ino#L3), [ESPHome voice_kit](https://github.com/esphome/home-assistant-voice-pe/blob/a0e98ab0359a3c788ee96d0fff6289c5c095547c/esphome/components/voice_kit/__init__.py#L131)).
- Read: write [resid, cmd, n+1], then read n+1 bytes, the first being a status byte ([ReSpeaker Lite](https://github.com/respeaker/ReSpeaker_Lite/blob/2ad81e22e773d1680793acdb3e14bb108d7566cb/xiao_esp32s3_arduino_examples/xiao_i2c_get_register_value/xiao_i2c_get_register_value.ino#L10-L24)); read commands set bit 7. Resource 240 = DFU controller (GETVERSION cmd 88), 241 = configuration ([voice_kit.h](https://github.com/esphome/home-assistant-voice-pe/blob/a0e98ab0359a3c788ee96d0fff6289c5c095547c/esphome/components/voice_kit/voice_kit.h#L12-L22), [L112](https://github.com/esphome/home-assistant-voice-pe/blob/a0e98ab0359a3c788ee96d0fff6289c5c095547c/esphome/components/voice_kit/voice_kit.h#L112)).
- Home Assistant Voice PE resets it from GPIO4 and updates its firmware over I2C DFU ([home-assistant-voice.yaml](https://github.com/esphome/home-assistant-voice-pe/blob/a0e98ab0359a3c788ee96d0fff6289c5c095547c/home-assistant-voice.yaml#L1739-L1745)) in blocks of up to 128 bytes ([voice_kit.h](https://github.com/esphome/home-assistant-voice-pe/blob/a0e98ab0359a3c788ee96d0fff6289c5c095547c/esphome/components/voice_kit/voice_kit.h#L22)).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 3 firmware proofs reached it (3 with console checks, 0 with a golden picture) on 3 devices, of 3 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 4 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 3 guesses marked in the code; none listed under Known discrepancies yet.

## Datasheets

- [xcore.ai product page (XMOS)](https://www.xmos.com/xcore-ai)

## Reference drivers

- [ESPHome voice_kit component](https://github.com/esphome/home-assistant-voice-pe/blob/a0e98ab0359a3c788ee96d0fff6289c5c095547c/esphome/components/voice_kit/voice_kit.cpp) (Voice PE)
- [respeaker/ReSpeaker_Lite examples](https://github.com/respeaker/ReSpeaker_Lite/blob/2ad81e22e773d1680793acdb3e14bb108d7566cb/xiao_esp32s3_arduino_examples)

## Devices using it (3 families, 4 variants)

[futureproofhomes/satellite1](../../../../../devices/futureproofhomes/src/satellite1), [nabucasa/home_assistant_voice_pe](../../../../../devices/nabucasa/src/home_assistant_voice_pe), [seeed/respeaker_lite](../../../../../devices/seeed/src/respeaker_lite)
