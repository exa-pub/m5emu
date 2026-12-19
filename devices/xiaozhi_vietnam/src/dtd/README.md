# Xiaozhi AI-IoT Vietnam DTD

ESP32-S3 board with a 240x320 TFT LCD (ILI9341, SPI) display; audio: unnamed.

Research records: `fork-xiaozhi-ai-iot-vietnam-dtd` (fit partial). Emulated as `--device xiaozhi-vietnam-dtd` ([mod.rs](mod.rs), [device.toml](device.toml)): the
ILI9341 (no IPS, X mirrored, backlight on GPIO 10), an I2S microphone and amplifier, BOOT, the
volume keys and the WS2812. The Vietnamese fork publishes this board's source but no image (its
releases and web flasher carry other boards); proven with the fork's own build of the board
(2.0.5.06, `scripts/xiaozhi/build.sh`, the `build` entry in [firmware.toml](firmware.toml)): it
boots to the Wi-Fi configuration screen in Vietnamese and plays its prompt.

Known discrepancies: the microphone and amplifier parts are not named (generic I2S parts, left
slot); the microSD slot (the SDMMC host's slot is empty in m5emu), the lamp and the optional
XPT2046 are not modelled; the breadboard's layout is an estimate. BOOT's audio test (in the Wi-Fi configuration mode) aborts in m5emu on all three of the fork's
boards with a heap assert (`insert_free_block`, "free list cannot have a null entry") found by
the next `malloc` of the audio input task, under the JIT and the interpreter alike; upstream
xiaozhi's audio test runs on m5emu's other boards. Whether the fork's build does the same on the
board (it moved the audio tasks' stacks to PSRAM and shrank them) is not known: open.

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; flash size unknown, PSRAM unknown
- Display: 240x320 TFT LCD (ILI9341, SPI); touch XPT2046 resistive (optional, CONFIG_TOUCH_PANEL_ENABLE, off in config.json)
- Audio: unnamed; mics: 1 x I2S; duplex full, echo reference software-only

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| mic | [I2S mic (part not named)](../../../../crates/chips/src/audio/i2s_mic) | I2S |
| display | [ILI9341](../../../../crates/chips/src/display/ili9341) | SPI |
| touch | [XPT2046](../../../../crates/chips/src/touch/xpt2046) | SPI |
| amp | [I2S amp (part not named)](../../../../crates/chips/src/audio/i2s_amp) | I2S |

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- firmware: [Vietnam xiaozhi fork: xiaozhi-ai-iot-vietnam-dtd](https://github.com/TienHuyIoT/xiaozhi-esp32_vietnam/tree/develop_vn/main/boards/xiaozhi-ai-iot-vietnam-dtd)
- sources: [xiaozhi-esp32_vietnam: xiaozhi-ai-iot-vietnam-dtd/config.h](https://github.com/TienHuyIoT/xiaozhi-esp32_vietnam/tree/develop_vn/main/boards/xiaozhi-ai-iot-vietnam-dtd/config.h), [xiaozhi-esp32_vietnam: xiaozhi-ai-iot-vietnam-dtd/config.json](https://github.com/TienHuyIoT/xiaozhi-esp32_vietnam/tree/develop_vn/main/boards/xiaozhi-ai-iot-vietnam-dtd/config.json), [xiaozhi-esp32_vietnam: xiaozhi-ai-iot-vietnam-dtd/xiaozhi_ai_iot_vietnam_dtd.cc](https://github.com/TienHuyIoT/xiaozhi-esp32_vietnam/tree/develop_vn/main/boards/xiaozhi-ai-iot-vietnam-dtd/xiaozhi_ai_iot_vietnam_dtd.cc)

## Looks (from the research only)

- inputs: BOOT GPIO0; Volume up GPIO2; Volume down GPIO1; optional XPT2046 touch

## Confidence

low - DIY breadboard-style reference wiring with a selectable SPI LCD (config.h lists ST7789/ILI9341/ILI9488/GC9A01 options; config.json picks ILI9341 240x320 non-IPS). Not a product; README only lists sdkconfig steps; the meaning of the name is not given. Memory and module unknown.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden recorded from the emulator; they reached 3 of 3 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
