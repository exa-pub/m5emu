# Xiaozhi AI-IoT Vietnam DTD

A board of the Vietnamese xiaozhi fork: DIY breadboard-style reference wiring, not a product, of
an ESP32-S3 with a selectable SPI LCD (config.h offers ST7789, ILI9341, ILI9488 and GC9A01;
config.json picks the ILI9341 240x320, not IPS). The fork does not say what the name means.

Emulated as `--device xiaozhi-vietnam-dtd` ([mod.rs](mod.rs), [device.toml](device.toml)): the
ILI9341 (no IPS, X mirrored, backlight on GPIO 10), an I2S microphone and amplifier, BOOT, the
volume keys and the WS2812. The fork publishes this board's source but no image (its releases
and web flasher carry other boards); [firmware.toml](firmware.toml) has a `build` entry for it.

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; flash size unknown, PSRAM unknown
- Display: 240x320 TFT LCD (ILI9341, SPI); touch XPT2046 resistive (optional,
  CONFIG_TOUCH_PANEL_ENABLE, off in config.json)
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

- source: [xiaozhi-ai-iot-vietnam-dtd](https://github.com/TienHuyIoT/xiaozhi-esp32_vietnam/tree/develop_vn/main/boards/xiaozhi-ai-iot-vietnam-dtd)
  in the Vietnamese fork

## Looks

- inputs: BOOT GPIO 0; volume up GPIO 2; volume down GPIO 1; optional XPT2046 touch

## Known discrepancies

- The microphone and amplifier parts are not named (generic I2S parts, left slot).
- The microSD slot (the SDMMC host's slot is empty in m5emu), the lamp and the optional XPT2046
  are not modelled.
- The breadboard's layout is an estimate; the memory and the module are unknown.
- BOOT's audio test (in the Wi-Fi configuration mode) aborts in m5emu on all three of the fork's
  boards with a heap assert (`insert_free_block`, "free list cannot have a null entry") found by
  the next `malloc` of the audio input task, under the JIT and the interpreter alike; upstream
  xiaozhi's audio test runs on m5emu's other boards. Whether the fork's build does the same on
  the board (it moved the audio tasks' stacks to PSRAM and shrank them) is not known: open.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden (recorded here); they reached 3 of 3 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
