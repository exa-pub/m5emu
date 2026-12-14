# XU316

XMOS voice DSP / co-processor, I2S + I2C/SPI.

## For the model

- XMOS xcore.ai running voice firmware (AEC, NS, beamforming): the ESP32 gets processed audio over I2S; control over I2C or SPI.
- m5emu: not modelled.

## Datasheets

- [xcore.ai product page (XMOS)](https://www.xmos.com/xcore-ai)

## Reference drivers

- [respeaker/ReSpeaker_Lite](https://github.com/respeaker/ReSpeaker_Lite)

## Devices using it (3 families, 4 variants)

[futureproofhomes/satellite1](../../../../../devices/futureproofhomes/src/satellite1), [nabucasa/home_assistant_voice_pe](../../../../../devices/nabucasa/src/home_assistant_voice_pe), [seeed/respeaker_lite](../../../../../devices/seeed/src/respeaker_lite)
