# HU-087

ESP32-S3 board with a 128x64 OLED (SSD1306, I2C) display; audio: unnamed.

Research records: `hu-087` (fit partial). Emulated as `--device hu-087` ([mod.rs](mod.rs), [device.toml](device.toml)): the SSD1306, the
I2S microphone and amplifier with its enable, the touch key. Proven with xiaozhi v2.6.0
(`hu-087`): it boots to the Wi-Fi configuration screen and plays its prompt; holding the touch
key raises the volume.

Known discrepancies: microphone, amplifier and the touch key's chip are unnamed generic parts;
the case's size and colour are a guess (the product page does not render), memory sizes are
xiaozhi's defaults.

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

- firmware images to test with: [firmware.toml](firmware.toml)
- product: https://fr.aliexpress.com/item/1005010207331462.html
- firmware: [xiaozhi board hu-087](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/hu-087)
- sources: [xiaozhi-esp32: hu-087/config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/hu-087/config.h), [xiaozhi-esp32: hu-087/hu_087_board.cc](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/hu-087/hu_087_board.cc), [xiaozhi-esp32: hu-087/README.md](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/hu-087/README.md)

## Looks

- inputs: touch button GPIO18 (click = chat, long press = volume up)
- battery: Li-ion (glued to the board; capacity not stated)

## Confidence

low - Code and README only; the AliExpress page did not render and no other source names the HU-087. Flashing needs a UART dongle on a header under the battery. Mic/amp parts, flash, PSRAM unknown (16 MB / octal only firmware-implied).

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 0 with console checks, 1 with a golden recorded from the emulator; they reached 2 of 3 modelled parts, not i2s_mic ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
