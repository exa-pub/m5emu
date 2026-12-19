# CH32V003 (Waveshare expander firmware)

WCH IO expander, I2C, I2C address 0x24.

## For the model

- WCH RISC-V MCU running Waveshare expander firmware: the model is of the firmware's register map, not the MCU. m5emu: modelled in [mod.rs](mod.rs).
- I2C address 0x24 ([custom_io_expander_ch32v003.h](https://github.com/waveshareteam/Waveshare-ESP32-components/blob/c98841fb730c1b9e50f86391d149c872541d0919/sensor/custom_io_expander_ch32v003/include/custom_io_expander_ch32v003.h#L81)).
- 8 IOs. Registers: direction 0x02 (1 = output), output 0x03, input 0x04, PWM duty 0x05 (0-255, backlight), ADC 0x06 (0-1023), RTC 0x07; plain register-byte writes and write-then-read ([custom_io_expander_ch32v003.c](https://github.com/waveshareteam/Waveshare-ESP32-components/blob/c98841fb730c1b9e50f86391d149c872541d0919/sensor/custom_io_expander_ch32v003/custom_io_expander_ch32v003.c#L20-L32), [L74](https://github.com/waveshareteam/Waveshare-ESP32-components/blob/c98841fb730c1b9e50f86391d149c872541d0919/sensor/custom_io_expander_ch32v003/custom_io_expander_ch32v003.c#L74)).

## Known discrepancies

Guesses of the model:

- Output pins read back their output level; an input with nothing driving it reads high.
- The ADC reads what the board sets (0 by default), the interrupt byte 0, the PWM duty starts at 0.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 17 firmware proofs reached it (8 with console checks, 16 with a golden picture) on 9 devices, of 17 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 2 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 2 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- [CH32V003 product page (WCH)](https://www.wch-ic.com/products/CH32V003.html)

## Reference drivers

- [Waveshare-ESP32-components: custom_io_expander_ch32v003](https://github.com/waveshareteam/Waveshare-ESP32-components/blob/c98841fb730c1b9e50f86391d149c872541d0919/sensor/custom_io_expander_ch32v003/custom_io_expander_ch32v003.c)

## Devices using it (4 families, 4 variants)

[waveshare/esp32_s3_cam](../../../../../devices/waveshare/src/esp32_s3_cam), [waveshare/esp32_s3_touch_lcd_4_3c](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_4_3c), [waveshare/esp32_c5_touch_lcd_2_8](../../../../../devices/waveshare/src/esp32_c5_touch_lcd_2_8), [waveshare/esp32_c6_touch_lcd_2_8](../../../../../devices/waveshare/src/esp32_c6_touch_lcd_2_8)
