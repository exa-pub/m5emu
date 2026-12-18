# STM32G030 (co-processor)

STMicroelectronics IO expander, I2C, I2C address 0x1A.

## For the model

- STM32 MCU with board-specific firmware (Echo Pyramid touch and LEDs): model the firmware's I2C protocol, not the MCU. m5emu: modelled ([mod.rs](mod.rs)).
- I2C address 0x1A; speaker restart 0xA0, RGB brightness 0x10/0x11, LED colour arrays from 0x20 and 0x60, 4 bytes per LED (B, G, R, 0), up to 13 LEDs per strip ([xiaozhi atoms3r_echo_pyramid.cc](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/m5stack/atoms3r-echo-pyramid/atoms3r_echo_pyramid.cc#L30-L40), [L169-L193](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/m5stack/atoms3r-echo-pyramid/atoms3r_echo_pyramid.cc#L169-L193)). Touch registers are (unverified).
- That the MCU is an STM32G030 is (unverified).

## Datasheets

- [Datasheet (ST)](https://www.st.com/resource/en/datasheet/stm32g030c6.pdf)

## Reference drivers

- [xiaozhi: m5stack/atoms3r-echo-pyramid](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/m5stack/atoms3r-echo-pyramid/atoms3r_echo_pyramid.cc)

## Devices using it (1 families, 1 variants)

[m5stack/atoms3r_echo_pyramid](../../../../../devices/m5stack/src/atoms3r_echo_pyramid)
