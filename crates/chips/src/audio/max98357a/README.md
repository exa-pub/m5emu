# MAX98357A

Analog Devices (Maxim) amplifier, I2S.

## For the model

- I2S input class-D amplifier with no control bus: a model is an I2S TX sink (m5emu plays the Core2 NS4168 this way). The only control is the SD_MODE pin ([linux max98357a.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/sound/soc/codecs/max98357a.c#L131)).

## Datasheets

- [Datasheet (Analog Devices)](https://www.analog.com/media/en/technical-documentation/data-sheets/MAX98357A-MAX98357B.pdf)

## Reference drivers

- [linux max98357a.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/sound/soc/codecs/max98357a.c)

## Devices using it (13 families, 17 variants)

[diy/bread_compact_esp32_s3](../../../../../devices/diy/src/bread_compact_esp32_s3), [lceda/eda_robot_pro](../../../../../devices/lceda/src/eda_robot_pro), [lceda/eda_tv_pro](../../../../../devices/lceda/src/eda_tv_pro), [lilygo/t_cameraplus_s3](../../../../../devices/lilygo/src/t_cameraplus_s3), [lilygo/t_circle_s3](../../../../../devices/lilygo/src/t_circle_s3), [lilygo/t_display_s3_pro_mvsr_lora](../../../../../devices/lilygo/src/t_display_s3_pro_mvsr_lora), [minsi/k08_dual](../../../../../devices/minsi/src/k08_dual), [nologo/xingzhi_cube](../../../../../devices/nologo/src/xingzhi_cube), [dfrobot/esp32_s3_ai_camera](../../../../../devices/dfrobot/src/esp32_s3_ai_camera), [lceda/eda_super_bear](../../../../../devices/lceda/src/eda_super_bear), [onju/onju_voice](../../../../../devices/onju/src/onju_voice), [raspiaudio/muse_proto](../../../../../devices/raspiaudio/src/muse_proto), [wdmomo/esp32_cgc](../../../../../devices/wdmomo/src/esp32_cgc)
