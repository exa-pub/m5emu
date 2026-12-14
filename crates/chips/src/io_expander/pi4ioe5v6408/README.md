# PI4IOE5V6408

Diodes Inc. IO expander, I2C, I2C address 0x43 or 0x44.

## For the model

- 8-bit GPIO expander with its own register map (ID at 0x01, direction 0x03, output 0x05, high-Z 0x07, input 0x0F).
- m5emu: not modelled.

## Datasheets

- [Datasheet (Diodes)](https://www.diodes.com/assets/Datasheets/PI4IOE5V6408.pdf)

## Reference drivers

- [esp-bsp: io_expander/esp_io_expander_pi4ioe5v6408](https://github.com/espressif/esp-bsp/tree/master/components/io_expander/esp_io_expander_pi4ioe5v6408)
- [M5Unified: utility/PI4IOE5V6408_Class.inl](https://github.com/m5stack/M5Unified/blob/master/src/utility/PI4IOE5V6408_Class.inl)

## Devices using it (5 families, 5 variants)

[m5stack/atoms3r_cam_m12_echo_base](../../../../../devices/m5stack/src/atoms3r_cam_m12_echo_base), [m5stack/atoms3r_echo_base](../../../../../devices/m5stack/src/atoms3r_echo_base), [m5stack/tab5](../../../../../devices/m5stack/src/tab5), [m5stack/atommatrix_echo_base](../../../../../devices/m5stack/src/atommatrix_echo_base), [m5stack/atoms3_echo_base](../../../../../devices/m5stack/src/atoms3_echo_base)
