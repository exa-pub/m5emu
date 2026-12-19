# NS4150B

Nsiway amplifier, analog (GPIO enable).

Modelled in m5emu: [mod.rs](mod.rs).

## For the model

- Analog amplifier with a GPIO enable at most: nothing for firmware to talk to, so no model is needed beyond the enable pin.
- m5emu: modelled in [mod.rs](mod.rs) as its CTRL pin on the speaker path: high plays (as esp_codec_dev drives the PA pin unless the board inverts it), low shuts the speaker off.

## Known discrepancies

- The gain is taken as 0 dB and CTRL pulse modes, if the part has any, are not modelled; the datasheet copy was not machine-readable here.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), baseline of the phase-1 audit (2026-12-19):

- E4: 220 firmware proofs (147 with console checks, 178 with a golden picture) on 98 devices that carry it ([catalog](../../../../../docs/catalog.md#chips)). Not instrumented: a proof may never address the chip, and goldens were recorded from the emulator.
- E3: 1 unit test in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E1: 1 entry under [Known discrepancies](#known-discrepancies).

## Datasheets

- [NS4150B.pdf](https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/products/atom/Atomic%20Echo%20Base/NS4150B.pdf) (m5stack.oss-cn-shenzhen.aliyuncs.com copy, from the research)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Devices using it (84 families, 92 variants)

[espressif/esp32_korvo](../../../../../devices/espressif/src/esp32_korvo), [espressif/esp32_p4_function_ev_board](../../../../../devices/espressif/src/esp32_p4_function_ev_board), [espressif/esp32_s3_box](../../../../../devices/espressif/src/esp32_s3_box), [espressif/esp32_s3_box_3](../../../../../devices/espressif/src/esp32_s3_box_3), [espressif/esp32_s3_box_lite](../../../../../devices/espressif/src/esp32_s3_box_lite), [espressif/esp32_s3_korvo_1](../../../../../devices/espressif/src/esp32_s3_korvo_1), [espressif/esp32_s3_korvo_2](../../../../../devices/espressif/src/esp32_s3_korvo_2), [espressif/esp32_s3_lcd_ev_board](../../../../../devices/espressif/src/esp32_s3_lcd_ev_board), [espressif/esp_vocat](../../../../../devices/espressif/src/esp_vocat), [m5stack/atom_echos3r](../../../../../devices/m5stack/src/atom_echos3r), [m5stack/atoms3r_cam_m12_echo_base](../../../../../devices/m5stack/src/atoms3r_cam_m12_echo_base), [m5stack/atoms3r_echo_base](../../../../../devices/m5stack/src/atoms3r_echo_base), [m5stack/tab5](../../../../../devices/m5stack/src/tab5), [espressif/esp32_s31_function_coreboard_1](../../../../../devices/espressif/src/esp32_s31_function_coreboard_1), [espressif/esp32_s31_korvo_1](../../../../../devices/espressif/src/esp32_s31_korvo_1), [espressif/esp_hi](../../../../../devices/espressif/src/esp_hi), [espressif/esp_mosaico](../../../../../devices/espressif/src/esp_mosaico), [espressif/esp_sensairshuttle](../../../../../devices/espressif/src/esp_sensairshuttle), [espressif/esp_spot](../../../../../devices/espressif/src/esp_spot), [m5stack/atommatrix_echo_base](../../../../../devices/m5stack/src/atommatrix_echo_base), [m5stack/atoms3_echo_base](../../../../../devices/m5stack/src/atoms3_echo_base), [m5stack/cardputer](../../../../../devices/m5stack/src/cardputer), [alientek/atk_dnesp32s3_box3](../../../../../devices/alientek/src/atk_dnesp32s3_box3), [assistant_core/box_1_83_2mic](../../../../../devices/assistant_core/src/box_1_83_2mic), [assistant_core/box_2_0_touch](../../../../../devices/assistant_core/src/box_2_0_touch), [guition/jc1060p470](../../../../../devices/guition/src/jc1060p470), [kevin/sp_dev](../../../../../devices/kevin/src/sp_dev), [labplus/mpython_v3](../../../../../devices/labplus/src/mpython_v3), [lckfb/szpi_esp32_s3](../../../../../devices/lckfb/src/szpi_esp32_s3), [magiclick/magiclick_2p4](../../../../../devices/magiclick/src/magiclick_2p4), [magiclick/magiclick_2p5](../../../../../devices/magiclick/src/magiclick_2p5), [maza_ai/esp32_s3](../../../../../devices/maza_ai/src/esp32_s3), [movecall/moji](../../../../../devices/movecall/src/moji), and 51 more: see [the catalog](../../../../../docs/catalog.md).
