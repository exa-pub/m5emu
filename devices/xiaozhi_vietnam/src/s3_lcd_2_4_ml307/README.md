# Xiaozhi AI-IoT Vietnam S3 LCD 2.4 ML307

ESP32-S3 board with a 2.4" 320x240 TFT LCD (ILI9341, SPI) display; audio: ES8311 + ES7210.

Research records: `fork-xiaozhi-ai-iot-vietnam-s3-lcd-2.4-ml307` (fit good). Emulated as `--device xiaozhi-vietnam-s3-lcd-2.4-ml307` ([mod.rs](mod.rs), [device.toml](device.toml)): the
ILI9341 landscape (half a turn, backlight on GPIO 42), the ES8311 and the ES7210 (at 0x41), BOOT,
the volume keys and the WS2812. The Vietnamese fork publishes this board's source but no image;
proven with the fork's own build of the board (2.0.5.06, `scripts/xiaozhi/build.sh`, the `build`
entry in [firmware.toml](firmware.toml)): it boots to the Wi-Fi configuration screen in
Vietnamese and plays its prompt.

Known discrepancies: despite the name no modem is driven by the board's code and none is
modelled; the board's PCA9557 option (`AUDIO_CODEC_USE_PCA9557`) is unused by its code and not
fitted; the amplifier, if any, is taken to be always on; the board's look is an estimate (no
photo). BOOT's audio test (in the Wi-Fi configuration mode) aborts in m5emu on all three of the fork's
boards with a heap assert (`insert_free_block`, "free list cannot have a null entry") found by
the next `malloc` of the audio input task, under the JIT and the interpreter alike; upstream
xiaozhi's audio test runs on m5emu's other boards. Whether the fork's build does the same on the
board (it moved the audio tasks' stacks to PSRAM and shrank them) is not known: open.

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; 16 MB flash, PSRAM unknown
- Display: 2.4" 320x240 TFT LCD (ILI9341, SPI)
- Audio: ES8311 + ES7210; mics: ? x analog; duplex full, echo reference board-loopback (unverified: ES7210 MIC3 as xiaozhi's AUDIO_INPUT_REFERENCE and BoxAudioCodec read it, no schematic read; wired in the model)

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| display | [ILI9341](../../../../crates/chips/src/display/ili9341) | SPI |

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- firmware: [Vietnam xiaozhi fork: xiaozhi-ai-iot-vietnam-s3-lcd-2.4-ml307](https://github.com/TienHuyIoT/xiaozhi-esp32_vietnam/tree/develop_vn/main/boards/xiaozhi-ai-iot-vietnam-s3-lcd-2.4-ml307)
- sources: [xiaozhi-esp32_vietnam: xiaozhi-ai-iot-vietnam-s3-lcd-2.4-ml307/config.h](https://github.com/TienHuyIoT/xiaozhi-esp32_vietnam/tree/develop_vn/main/boards/xiaozhi-ai-iot-vietnam-s3-lcd-2.4-ml307/config.h), [xiaozhi-esp32_vietnam: xiaozhi-ai-iot-vietnam-s3-lcd-2.4-ml307/xiaozhi-ai-iot-vietnam-s3-lcd-2.4-ml307.cc](https://github.com/TienHuyIoT/xiaozhi-esp32_vietnam/tree/develop_vn/main/boards/xiaozhi-ai-iot-vietnam-s3-lcd-2.4-ml307/xiaozhi-ai-iot-vietnam-s3-lcd-2.4-ml307.cc), [xiaozhi-esp32_vietnam: xiaozhi-ai-iot-vietnam-s3-lcd-2.4-ml307/config.json](https://github.com/TienHuyIoT/xiaozhi-esp32_vietnam/tree/develop_vn/main/boards/xiaozhi-ai-iot-vietnam-s3-lcd-2.4-ml307/config.json), [xiaozhi-esp32: szpi-esp32s3/config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/lckfb/szpi-esp32s3/config.h)

## Looks (from the research only)

- inputs: BOOT GPIO0; Volume up GPIO3; Volume down GPIO46
- battery: power_manager.h reads ADC1 channel 9; not instantiated in the board class

## Confidence

low - Despite the name, the board class is a WifiBoard with no ML307 code, so the 4G modem is not verified. The README is a copy of the zhengchen-cam README. Audio section copied from LCKFB 立创实战派 S3 but display pins differ, so it is a different, unidentified board. 16 MB from the 16m partition table.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden recorded from the emulator; they reached 3 of 3 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
