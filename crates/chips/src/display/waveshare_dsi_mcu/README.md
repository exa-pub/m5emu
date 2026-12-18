# Waveshare DSI display MCU

The microcontroller on Waveshare's MIPI-DSI display boards (10.1-DSI-TOUCH-A and others) at I2C
0x45, after the Raspberry Pi touchscreen's ATtiny. The part is not named. Stub in [mod.rs](mod.rs):
registers read back as written; 0x96 is the backlight's brightness.

## For the model

- Brightness: register 0x96, one byte ([xiaozhi `esp32-p4-nano`](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-p4-nano)).
- The register range 0x80..0x9F of the Raspberry Pi panel's ATtiny it follows ([Linux rpi-panel-attiny-regulator.c](https://github.com/torvalds/linux/blob/master/drivers/regulator/rpi-panel-attiny-regulator.c)).
