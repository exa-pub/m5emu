# ElectronBot

Open-hardware ESP32-S3 desk robot with six servo joints and a round 240x240 TFT LCD face (GC9A01,
SPI); audio: I2S microphone and amplifier, the speaker in the head.

Emulated as `--device electron-bot` ([mod.rs](mod.rs), [device.toml](device.toml)): the GC9A01
face, the I2S microphone and amplifier, BOOT, the charger's status on GPIO 14. Firmware:
[firmware.toml](firmware.toml).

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

- product: https://oshwhub.com/txp666/electronbot-ai
- sources: [xiaozhi board electron-bot](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/electron-bot)
  ([config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/electron-bot/config.h), [README.md](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/electron-bot/README.md))

## Looks

- 6 DOF: arm pitch and roll x2, body rotation, head tilt (2 g servos); speaker in the head;
  power and charge port at the rear of the base ([OSHWHub](https://oshwhub.com/txp666/electronbot-ai));
  size not published
- inputs: BOOT (GPIO 0); 6 PWM servos: right pitch GPIO 5, right roll GPIO 4, left pitch GPIO 7,
  left roll GPIO 15, body GPIO 6, head GPIO 16
- battery: Li-ion (capacity not stated); ADC1 CH2 voltage sense

## Known discrepancies

- The six servos are not modelled (their PWM goes nowhere), nor the battery ADC.
- The board is taken to be on USB and charging (GPIO 14 low).
- The face's row direction is what xiaozhi's mirror in Y implies.
- The microphone and amplifier are unnamed generic parts.
- The looks are estimated from xiaozhi's render.
- Known from the board code only (the OSHWHub page says only 'ESP32', no BOM): the module, PSRAM
  and flash are unknown (16 MB and octal PSRAM only implied by the firmware).

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden (recorded here); they reached 3 of 3 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 2 guesses marked in the code.
