# Xiaozhi AI-IoT Vietnam NVT

A board of the Vietnamese xiaozhi fork: the [DTD](../dtd/README.md)'s breadboard wiring with
another LCD (config.json picks an ST7789 240x280) on other pins; not a product. Its build name in
config.json is `xiaozhi-ai-iot-vietnam-vnt`.

Emulated as `--device xiaozhi-vietnam-nvt` ([mod.rs](mod.rs), [device.toml](device.toml)): the
DTD's wiring with a 240 × 280 ST7789 (gap 20 rows, inverted, backlight on GPIO 3). The fork
publishes this board's source but no image; [firmware.toml](firmware.toml) has a `build` entry
for it.

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; flash size unknown, PSRAM unknown
- Display: 240x280 TFT LCD (ST7789, SPI); touch XPT2046 resistive (optional,
  CONFIG_TOUCH_PANEL_ENABLE, off in config.json)
- Audio: unnamed; mics: 1 x I2S; duplex full, echo reference software-only

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| mic | [I2S mic (part not named)](../../../../crates/chips/src/audio/i2s_mic) | I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| touch | [XPT2046](../../../../crates/chips/src/touch/xpt2046) | SPI |
| amp | [I2S amp (part not named)](../../../../crates/chips/src/audio/i2s_amp) | I2S |

## Links

- source: [xiaozhi-ai-iot-vietnam-nvt](https://github.com/TienHuyIoT/xiaozhi-esp32_vietnam/tree/develop_vn/main/boards/xiaozhi-ai-iot-vietnam-nvt)
  in the Vietnamese fork

## Looks

- inputs: BOOT GPIO 0; volume up GPIO 2; volume down GPIO 1; optional XPT2046 touch

## Known discrepancies

- Those of the DTD ([its list](../dtd/README.md#known-discrepancies)): generic I2S parts, no
  microSD, lamp or touch, an estimated layout, and BOOT's audio test aborting in m5emu with a
  heap assert (open whether the fork's build does the same on the board).
- The glass is taken to be rows 20..300 of the ST7789's RAM.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden (recorded here); they reached 3 of 3 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
