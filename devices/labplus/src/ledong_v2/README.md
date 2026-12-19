# Labplus Ledong V2

ESP32-S3 board with a 320x172 TFT LCD (JD9853 (driven with the ST7789 driver), SPI) display; audio: ES8388; camera: yes, sensor unnamed.

Research records: `labplus-ledong-v2` (fit good). Emulated as `--device ledong-v2` ([mod.rs](mod.rs), [device.toml](device.toml)): the
JD9853 glass (no select line, its backlight on GPIO 34), the ES8388, keys A and B, the RGB LED,
and the STM8 co-processor as a stub that takes xiaozhi's LCD-reset command, on quad PSRAM.
xiaozhi v2.6.0's release image of this board is built for xiaozhi's default octal PSRAM (the
board's `config.json` adds nothing) while the board carries quad PSRAM (the board's xiaozhi
README asks to switch the PSRAM to quad mode; Labplus's own MicroPython port configures quad): it
aborts in `octal_psram` and restarts, in m5emu as on the board. No other image is published.
Proven with that release's own source built for quad PSRAM (`scripts/xiaozhi/build.sh`, the
`build` entry in [firmware.toml](firmware.toml)): it boots to the Wi-Fi configuration screen and
plays its prompt; key A starts the audio test.

Known discrepancies: the camera, the sensors, the touch keys, the buzzer and the STM8's motors,
battery reading and reset of the LCD are not modelled; the backlight's polarity, the glass's
mounting and the board's outline are taken from the mPython V3 (no drawing or photo was found);
the RGB LED is taken to be one WS2812.

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; 16 MB flash, 8 MB quad PSRAM. README: 8 MB PSRAM + 16 MB flash, switch PSRAM to quad mode; Labplus MicroPython port (labplus_Ledong_v2) also uses quad PSRAM and 16 MB flash
- Display: 320x172 TFT LCD (JD9853 (driven with the ST7789 driver), SPI)
- Audio: ES8388; duplex full, echo reference software-only
- Camera: yes, sensor unnamed

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8388](../../../../crates/chips/src/audio/es8388) | I2C + I2S |
| display | [JD9853](../../../../crates/chips/src/display/jd9853) | SPI |
| display (alt) | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| ioexp | [STM8 (co-processor)](../../../../crates/chips/src/io_expander/stm8) | I2C |

Other parts: buzzer (IO21); RGB LED (IO16)

## Links

- firmware: [xiaozhi board labplus/ledong-v2](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/labplus/ledong-v2)
- firmware: [Labplus MicroPython firmware (port/boards/labplus_Ledong_v2)](https://github.com/labplus-cn/mpython_esp32s3/tree/dev/port/boards/labplus_Ledong_v2)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- inputs: A button (IO0); B button (IO46); touch keys P Y T H O N (I2C); 6-axis IMU (I2C); magnetometer (I2C); light sensor (I2C); sound trigger (IO6)
- battery: battery level read through the STM8 coprocessor (3.3-4.2 V range)

## Confidence

low - Board code + README + Labplus MicroPython port only; no vendor product page found. Pinout matches mPython V3 (same I2S/I2C pins, ES8388), so it is likely a V3-derived robot/'pro' board with an STM8 motor/battery coprocessor, but mics, amp, speaker, screen size and sensor parts are unverified.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden recorded from the emulator; they reached 3 of 3 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
