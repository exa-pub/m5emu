# HU-087

ESP32-S3 board with a 128x64 OLED (SSD1306, I2C), an I2S microphone and amplifier and a touch
key. Known from xiaozhi's board code and README only; no other source names the HU-087.
Flashing needs a UART dongle on a header under the battery.

Emulated as `--device hu-087` ([mod.rs](mod.rs), [device.toml](device.toml)): the SSD1306, the
I2S microphone and amplifier with its enable, the touch key. Firmware:
[firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; 16 MB flash, PSRAM unknown
- Display: 128x64 OLED (SSD1306, I2C)
- Audio: unnamed; mics: 1 x I2S; duplex full, echo reference software-only

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| mic | [I2S mic (part not named)](../../../../crates/chips/src/audio/i2s_mic) | I2S |
| display | [SSD1306](../../../../crates/chips/src/display/ssd1306) | I2C |
| amp | [I2S amp (part not named)](../../../../crates/chips/src/audio/i2s_amp) | I2S |

## Links

- product: https://fr.aliexpress.com/item/1005010207331462.html (does not render)
- [xiaozhi board hu-087](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/hu-087):
  [config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/hu-087/config.h), [hu_087_board.cc](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/hu-087/hu_087_board.cc), [README](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/hu-087/README.md)

## Looks

- inputs: touch key (GPIO 18: a click chats, a long press raises the volume)
- battery: Li-ion (glued to the board; capacity not stated)

## Known discrepancies

- The microphone, the amplifier and the touch key's chip are unnamed generic parts.
- The case's size and colour are a guess (the product page does not render).
- The memory sizes are xiaozhi's defaults (16 MB, octal PSRAM only implied by the firmware).

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 0 with console checks, 1 with a golden (recorded here); they reached 2 of 3 modelled parts, not i2s_mic ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
