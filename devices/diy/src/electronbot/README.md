# ElectronBot

ESP32-S3 board with a 240x240 TFT LCD (GC9A01, SPI) display; audio: unnamed.

Research records: `electron-bot` (fit partial). Emulated as `--device electron-bot` ([mod.rs](mod.rs), [device.toml](device.toml)): the GC9A01
face, the I2S microphone and amplifier, BOOT, the charger's status on GPIO 14. Proven with
xiaozhi v2.6.0 (`electron-bot`): it boots to the Wi-Fi configuration screen, plays its prompt and
starts its WebSocket control server; BOOT starts the audio test.

Known discrepancies: the six servos are not modelled (their PWM goes nowhere), nor the battery
ADC; the board is taken to be on USB and charging (GPIO 14 low); the face's row direction is
what xiaozhi's mirror in Y implies; microphone and amplifier are unnamed generic parts; the
looks are estimated from xiaozhi's render.

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; 16 MB flash, PSRAM unknown
- Display: 240x240 TFT LCD (GC9A01, SPI)
- Audio: unnamed; mics: 1 x I2S; duplex full, echo reference software-only

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| mic | [I2S mic (part not named)](../../../../crates/chips/src/audio/i2s_mic) | I2S |
| display | [GC9A01](../../../../crates/chips/src/display/gc9a01) | SPI |
| amp | [I2S amp (part not named)](../../../../crates/chips/src/audio/i2s_amp) | I2S |

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- product: https://oshwhub.com/txp666/electronbot-ai
- firmware: [xiaozhi board electron-bot](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/electron-bot)
- sources: [xiaozhi-esp32: electron-bot/config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/electron-bot/config.h), [xiaozhi-esp32: electron-bot/README.md](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/electron-bot/README.md)

## Looks

- desk robot, 6 DOF: arm pitch and roll x2, body rotation, head tilt (2 g servos); speaker in the head; power/charge port at the rear of the base ([OSHWHub](https://oshwhub.com/txp666/electronbot-ai)); size not published
- inputs: BOOT button GPIO0; 6 PWM servos: right pitch GPIO5, right roll GPIO4, left pitch GPIO7, left roll GPIO15, body GPIO6, head GPIO16
- battery: Li-ion (capacity not stated); ADC1 CH2 voltage sense

## Confidence

low - Board code only for audio/display; oshwhub page says only 'ESP32', PWM-driven servos, speaker in head, no BOM. Mic/amp parts, module, PSRAM and flash unknown (16 MB / octal PSRAM only firmware-implied).

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden recorded from the emulator; they reached 3 of 3 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 2 guesses marked in the code.
