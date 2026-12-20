# Xiaozhi AI-IoT Vietnam S3 LCD 2.4 ML307

An unidentified ESP32-S3 board of the Vietnamese xiaozhi fork with a 2.4" 320x240 TFT LCD
(ILI9341, SPI); audio: ES8311 + ES7210. Its audio section is copied from the LCKFB 立创实战派 S3,
but the display pins differ.

Emulated as `--device xiaozhi-vietnam-s3-lcd-2.4-ml307` ([mod.rs](mod.rs),
[device.toml](device.toml)): the ILI9341 landscape (half a turn, backlight on GPIO 42), the
ES8311 and the ES7210 (at 0x41), BOOT, the volume keys and the WS2812. The fork publishes the
board's source but no image; [firmware.toml](firmware.toml) builds one.

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; 16 MB flash (the 16m partition table), PSRAM unknown
- Audio: ES8311 + ES7210; mics: ? x analog; duplex full, echo reference board-loopback (unverified:
  ES7210 MIC3 as xiaozhi's AUDIO_INPUT_REFERENCE and BoxAudioCodec read it, no schematic read;
  wired in the model)

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| display | [ILI9341](../../../../crates/chips/src/display/ili9341) | SPI |

## Links

- sources: [the fork's board](https://github.com/TienHuyIoT/xiaozhi-esp32_vietnam/tree/develop_vn/main/boards/xiaozhi-ai-iot-vietnam-s3-lcd-2.4-ml307) ([config.h](https://github.com/TienHuyIoT/xiaozhi-esp32_vietnam/tree/develop_vn/main/boards/xiaozhi-ai-iot-vietnam-s3-lcd-2.4-ml307/config.h), [config.json](https://github.com/TienHuyIoT/xiaozhi-esp32_vietnam/tree/develop_vn/main/boards/xiaozhi-ai-iot-vietnam-s3-lcd-2.4-ml307/config.json)),
  [xiaozhi szpi-esp32s3/config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/lckfb/szpi-esp32s3/config.h)

## Looks

- inputs: BOOT (GPIO 0); volume up (GPIO 3); volume down (GPIO 46)
- battery: power_manager.h reads ADC1 channel 9; not instantiated in the board class

## Known discrepancies

- Despite the name the board's code drives no modem (a WifiBoard with no ML307 code) and none is
  modelled.
- The board's PCA9557 option (`AUDIO_CODEC_USE_PCA9557`) is unused by its code and not fitted.
- The amplifier, if any, is taken to be always on.
- The board's look is an estimate (no photo).
- BOOT's audio test (in the Wi-Fi configuration mode) aborts in m5emu on all three of the fork's
  boards with a heap assert (`insert_free_block`, "free list cannot have a null entry") at the
  next `malloc` of the audio input task, under the JIT and the interpreter alike; upstream
  xiaozhi's audio test runs on m5emu's other boards. Whether the fork's build does the same on the
  board (it moved the audio tasks' stacks to PSRAM and shrank them) is not known: open.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden (recorded here); they reached 3 of 3 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
