# CST3530

Hynitron touch controller, I2C. Modelled in [mod.rs](mod.rs): 32-bit commands, the checksummed report, the information block.

## For the model

- I2C 0x1A in SensorLib ([SensorLib](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvCST3530.hpp#L37)); xiaozhi uses the Waveshare `esp_lcd_touch_cst3530` component's address constant (value not checked).
- Commands are 32-bit words written over I2C: read 0xD0070000, info 0xD0030000, clear 0xD00002AB, sleep 0xD00022AB; up to 5 fingers ([SensorLib](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvCST3530.hpp#L113)).
- A bad frame happens on real units: xiaozhi's CoreP4X board discards failed reads instead of aborting ([board](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/m5stack/corep4x/m5stack_corep4x.cc#L205)).
- m5emu: modelled.

## Datasheets

- No official datasheet from the maker linked yet.

## Known discrepancies

Guesses of the model:

- A pressed finger has event 2 (the drivers only need it non-zero); a lift is reported once as
  a record with event 0; pressure reads 0x30.
- After a clear (0xD00002AB) the report reads zeros until the next scan (10 ms) while touched;
  INT pulses low for 1 ms per report.
- The information block holds only the 0xCACA marker and the resolution; the rest reads 0.
- After the sleep command the chip does not acknowledge until reset. Bad frames (which
  xiaozhi's CoreP4X board discards) are not produced. The address of the Waveshare component
  xiaozhi uses was not checked; SensorLib's is 0x1A.

## Reference drivers

- [LovyanGFX: Touch_CSTxxx.inl (Touch_CST3530)](https://github.com/lovyan03/LovyanGFX/blob/6b09d5c3bec906ad1b4b736ef5bb0060f097cdf9/src/lgfx/v1/touch/Touch_CSTxxx.inl#L35)
- [SensorLib: TouchDrvCST3530.cpp](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvCST3530.cpp)
- [xiaozhi: m5stack_corep4x.cc](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/m5stack/corep4x/m5stack_corep4x.cc)

## Devices using it (3 families, 3 variants)

[m5stack/corep4x](../../../../../devices/m5stack/src/corep4x), [waveshare/esp32_c5_touch_lcd_2_8](../../../../../devices/waveshare/src/esp32_c5_touch_lcd_2_8), [waveshare/esp32_c6_touch_lcd_2_8](../../../../../devices/waveshare/src/esp32_c6_touch_lcd_2_8)
