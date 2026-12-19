# ETA6098

ETA Solutions PMIC / charger / gauge, no data bus.

Modelled in m5emu: [mod.rs](mod.rs) (the cell, a constant-current charge and the status output).

## For the model

- Li-ion charger without a data bus (that it is linear: unverified): firmware sees at most a charge-status pin or a battery ADC divider.

## Known discrepancies

- No ETA6098 datasheet: STAT is modelled as on the ETA6096/ETA6986 ([ETA6096](https://wmsc.lcsc.com/wmsc/upload/file/pdf/v2/lcsc/2307171444_etasolution-ETA6096D3K_C7465538.pdf), [ETA6986](https://wmsc.lcsc.com/wmsc/upload/file/pdf/v2/lcsc/2307171444_etasolution-ETA6986F3W_C7465539.pdf)): open drain, low while charging (guess).
- The charge current is a board parameter (default 500 mA) tapering over the last tenth to 4.2 V (guess).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), baseline of the phase-1 audit (2026-12-19):

- E4: 64 firmware proofs (40 with console checks, 48 with a golden picture) on 21 devices that carry it ([catalog](../../../../../docs/catalog.md#chips)). Not instrumented: a proof may never address the chip, and goldens were recorded from the emulator.
- E3: 1 unit test in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E1: 2 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- No official datasheet from the maker linked yet.

## Devices using it (21 families, 25 variants)

[waveshare/esp32_s3_audio_board](../../../../../devices/waveshare/src/esp32_s3_audio_board), [waveshare/esp32_s3_cam](../../../../../devices/waveshare/src/esp32_s3_cam), [waveshare/esp32_s3_epaper_1_54](../../../../../devices/waveshare/src/esp32_s3_epaper_1_54), [waveshare/esp32_s3_lcd_0_85](../../../../../devices/waveshare/src/esp32_s3_lcd_0_85), [waveshare/esp32_s3_rlcd_4_2](../../../../../devices/waveshare/src/esp32_s3_rlcd_4_2), [waveshare/esp32_s3_touch_amoled_1_32](../../../../../devices/waveshare/src/esp32_s3_touch_amoled_1_32), [waveshare/esp32_s3_touch_amoled_1_43c](../../../../../devices/waveshare/src/esp32_s3_touch_amoled_1_43c), [waveshare/esp32_s3_touch_lcd_1_46](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_1_46), [waveshare/esp32_s3_touch_lcd_1_54](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_1_54), [waveshare/esp32_s3_touch_lcd_1_85](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_1_85), [waveshare/esp32_s3_touch_lcd_3_49](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_3_49), [waveshare/esp32_s3_touch_lcd_7c](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_7c), [waveshare/esp32_c5_touch_lcd_1_69](../../../../../devices/waveshare/src/esp32_c5_touch_lcd_1_69), [waveshare/esp32_c5_touch_lcd_2_8](../../../../../devices/waveshare/src/esp32_c5_touch_lcd_2_8), [waveshare/esp32_c6_epaper_1_54](../../../../../devices/waveshare/src/esp32_c6_epaper_1_54), [waveshare/esp32_c6_lcd_0_85](../../../../../devices/waveshare/src/esp32_c6_lcd_0_85), [waveshare/esp32_c6_lcd_1_69](../../../../../devices/waveshare/src/esp32_c6_lcd_1_69), [waveshare/esp32_c6_touch_amoled_1_32](../../../../../devices/waveshare/src/esp32_c6_touch_amoled_1_32), [waveshare/esp32_c6_touch_amoled_1_43](../../../../../devices/waveshare/src/esp32_c6_touch_amoled_1_43), [waveshare/esp32_c6_touch_lcd_1_54](../../../../../devices/waveshare/src/esp32_c6_touch_lcd_1_54), [waveshare/esp32_c6_touch_lcd_2_8](../../../../../devices/waveshare/src/esp32_c6_touch_lcd_2_8)
