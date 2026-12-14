# ESP32-C5

Espressif SoC.

Also listed in the research as: ESP32-C5 (co-processor) (radio co-processor).

## For the model

- Also a Wi-Fi co-processor of ESP32-P4 boards via ESP-Hosted (SDIO, SPI or UART; [esp-hosted-mcu README](https://github.com/espressif/esp-hosted-mcu/blob/d064eadda3c4d9395d65ecc952affd87d395f68c/README.md#L109-L131)). Which bus a board uses is per board.
- Single-core RISC-V, up to 240 MHz (160 MHz with flash encryption, silicon errata) ([toolchain](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/tools/cmake/toolchain-esp32c5.cmake#L1), [Kconfig.cpu](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/esp_system/port/soc/esp32c5/Kconfig.cpu#L1-L24), [soc_caps.h](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32c5/include/soc/soc_caps.h#L163)).
- Dual-band (2.4 + 5 GHz) Wi-Fi 6, BLE, 802.15.4 ([soc_caps.h](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32c5/include/soc/soc_caps.h#L44-L99), [Wi-Fi 6 / 5G](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32c5/include/soc/soc_caps.h#L621-L627)).
- m5emu models it in this crate ([src](src)): the core (RV32IMAC) takes its interrupts from a CLIC, as the C5 has no PLIC/INTPRI; the C6's IP is reused where the registers are the C6's (compared header by header); PSRAM sits behind the same 512-entry MMU as the flash (`ext_mem_defs.h`). The device [waveshare/esp32_c5_touch_lcd_1_69](../../../devices/waveshare/src/esp32_c5_touch_lcd_1_69) uses it.
- Mask ROM: `esp32c5_rev100_rom.elf` (wafer v1.x, the production silicon; `rev0` is the engineering sample) from [esp-rom-elfs 20260528](https://github.com/espressif/esp-rom-elfs/releases/tag/20260528). The second-stage bootloader is at flash offset 0x2000.

## What real firmware does on it

xiaozhi v2.6.0 for the ESP32-C5-Touch-LCD-1.69 (ESP-IDF v6.1): the ROM prints its banner and
loads the bootloader; the bootloader (built without logging) loads the app; the app finds the
8 MB PSRAM and the flash in QIO mode, starts FreeRTOS on the CLIC, initialises the ST7789 over
SPI2 + AHB DMA and LVGL, and draws. It then aborts in `InitializeTouch` because the CST816S
touch controller (and the TCA9554, BQ27220, ES8311 on the same bus) is not modelled yet.

## Modelled

CLIC (levels, thresholds, hardware vectoring, level/edge pending), interrupt matrix (84 sources,
6-bit routes), INTPRI software interrupts, UART0/1, USB-Serial/JTAG, systimer, timer groups,
SPI0/1 (flash and PSRAM commands, the MMU registers), GP-SPI2 with the AHB DMA (separate
link-address registers), GPIO matrix (the C5's register layout) and IO_MUX, eFuse (chip revision,
PSRAM capacity), PCR (ready bits, clock fields), LP_CLKRST/LP_AON/LP_TIMER/LP_WDT, the analog I2C
masters, SHA/AES/RSA, the RNG, the cache controller's operation-done bits.

## Known discrepancies

- The strapping register reads 0x18 (SPI boot); the value is a guess from the ROM's decoding.
- `PCR_SYSCLK_FREQ_QUERY_0` reads SPLL 480 MHz and FOSC 20 MHz; the register header's defaults
  differ and are probably not what silicon reports.
- An edge-triggered CLIC interrupt stays pending until software clears it; whether the C5's
  CLIC clears it on hardware vectoring is not documented.
- No WiFi 6, BLE or 802.15.4 radio, no LEDC (the backlight PWM), I2C devices only through the
  board, no timing model: one cycle per instruction at 240 MHz, flash and PSRAM as fast as SRAM.

## Datasheets

- [Datasheet](https://www.espressif.com/sites/default/files/documentation/esp32-c5_datasheet_en.pdf)
- [Technical reference manual (register map)](https://www.espressif.com/sites/default/files/documentation/esp32-c5_technical_reference_manual_en.pdf)
- [Product page](https://www.espressif.com/en/products/socs/esp32-c5)

## Reference drivers

- [esp-idf: components/soc/esp32c5](https://github.com/espressif/esp-idf/tree/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32c5) (register headers, soc_caps.h)
- [esp-rs/esp-hal: esp-metadata/devices](https://github.com/esp-rs/esp-hal/tree/c2a815462da3d8a1091ca64a7fc6fca7c4aad1a8/esp-metadata/devices) (per-chip peripheral metadata)
- [espressif/qemu: hw/riscv/esp32c5.c](https://github.com/espressif/qemu/blob/093b0c343e5457f16ead57d89cf2a75361cf3acf/hw/riscv/esp32c5.c) (a working machine model)
- [espressif/esp-hosted-mcu](https://github.com/espressif/esp-hosted-mcu/blob/d064eadda3c4d9395d65ecc952affd87d395f68c/README.md)

## Devices using it (7 families, 7 variants)

[espressif/esp_sensairshuttle](../../../devices/espressif/src/esp_sensairshuttle), [espressif/esp_spot](../../../devices/espressif/src/esp_spot), [movecall/moji2](../../../devices/movecall/src/moji2), [waveshare/esp32_c5_touch_lcd_1_69](../../../devices/waveshare/src/esp32_c5_touch_lcd_1_69), [waveshare/esp32_c5_touch_lcd_2_8](../../../devices/waveshare/src/esp32_c5_touch_lcd_2_8), [waveshare/esp32_c5_touch_lcd_3_5](../../../devices/waveshare/src/esp32_c5_touch_lcd_3_5), [wireless_tag/wtp4c5mp07s](../../../devices/wireless_tag/src/wtp4c5mp07s)
