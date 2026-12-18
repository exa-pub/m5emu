# Labplus Ledong V2

ESP32-S3 board with a 320x172 TFT LCD (JD9853 (driven with the ST7789 driver), SPI) display; audio: ES8388; camera: yes, sensor unnamed.

Research records: `labplus-ledong-v2` (fit good). Not emulated: xiaozhi v2.6.0's image of this board ([firmware.toml](firmware.toml)) is built with
xiaozhi's default octal PSRAM (the board's `config.json` adds nothing), while the board carries
quad PSRAM (the board's xiaozhi README asks to switch the PSRAM to quad mode; Labplus's own
MicroPython port configures quad): with the board's quad PSRAM modelled, the image aborts in
`octal_psram` ("PSRAM chip is not connected, or wrong PSRAM line mode") and restarts, as it would
on the board. No other image of firmware for it can be downloaded. Its pins are known (xiaozhi's
config.h: I2C SDA 44, SCL 43 with the ES8388 at 0x10; I2S MCLK 39, LRCK 42, BCLK 41, out 38, in
40; the JD9853 on SCLK 36, MOSI 37, D/C 35, a 172-column glass at RAM column 34; keys on 0 and 46).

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
