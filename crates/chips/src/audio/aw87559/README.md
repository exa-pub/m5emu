# AW87559

Awinic class-K amplifier, I2C control + analog input. I2C address 0x5B on the Echo Pyramid ([xiaozhi atoms3r_echo_pyramid.cc](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/m5stack/atoms3r-echo-pyramid/atoms3r_echo_pyramid.cc#L31)).

## For the model

- Reg 0x00 reads ID 0x5A; 0x01 system control; 0x06 PA gain (low 5 bits) ([xiaozhi atoms3r_echo_pyramid.cc](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/m5stack/atoms3r-echo-pyramid/atoms3r_echo_pyramid.cc#L42)).
- m5emu: modelled ([mod.rs](mod.rs)).

## Datasheets

- [DS_AW87559_EN_V1.4.pdf](https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1214/DS_AW87559_EN_V1.4.pdf) (m5stack-doc.oss-cn-shenzhen.aliyuncs.com copy, from the research)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [xiaozhi atoms3r_echo_pyramid.cc (Aw87559 class)](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/m5stack/atoms3r-echo-pyramid/atoms3r_echo_pyramid.cc#L135)

## Devices using it (1 families, 1 variants)

[m5stack/atoms3r_echo_pyramid](../../../../../devices/m5stack/src/atoms3r_echo_pyramid)
