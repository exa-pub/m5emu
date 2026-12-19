# ESP32-C6

Espressif SoC.

Also listed in the research as: ESP32-C6 (co-processor) (radio co-processor).

## For the model

- Also the usual Wi-Fi co-processor of ESP32-P4 boards via ESP-Hosted (SDIO, SPI or UART; [esp-hosted-mcu README](https://github.com/espressif/esp-hosted-mcu/blob/d064eadda3c4d9395d65ecc952affd87d395f68c/README.md#L124-L131)). Which bus a board uses is per board.
- Single-core RISC-V HP core, up to 160 MHz, plus an LP core ([SOC_LP_CORE_SUPPORTED](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32c6/include/soc/soc_caps.h#L47)) ([toolchain](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/tools/cmake/toolchain-esp32c6.cmake#L1), [Kconfig.cpu](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/esp_system/port/soc/esp32c6/Kconfig.cpu#L13-L16), [soc_caps.h](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32c6/include/soc/soc_caps.h#L147)).
- Wi-Fi 6 (2.4 GHz), BLE, 802.15.4 ([soc_caps.h](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32c6/include/soc/soc_caps.h#L38-L44), [Wi-Fi 6](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32c6/include/soc/soc_caps.h#L520-L524)).
- m5emu models it in this crate ([src](src)), including the SDIO slave (`esp_periph::sdio_slave`: HINF, SLC, SLCHOST at 0x6001_6000..0x6001_8FFF, SLC0 interrupt source 64): as a co-processor it runs ESP-Hosted's slave firmware on the Waveshare ESP32-P4-WIFI6-Touch-LCD-4B (`--coprocessor`), and Wi-Fi runs through it end to end: the P4's factory UI scans, connects and gets an address by DHCP. An ESP-Hosted 1.4.7 slave built from source does the same for the XC and X sizes of that board, whose vendor publishes no C6 image. That image's PHY (344, ESP-IDF v5.5.5) waits on two calibration handshakes in the modem block (`+0x418`, `+0x810`/`+0x814`, `src/wifi.rs`) that the C5's PHY has as well; both answer done at once (a guess). Its BLE controller initialises on the modem as it is: ESP-IDF v5.5's `bleprph` example (NimBLE) gets through controller init and enable, host sync and its first advertising set; the one block the host needed was the controller's AES engine at 0x600A_9400 (`src/ble_sec.rs`, read off `r_ble_hw_encrypt_block`). With modem sleep (`CONFIG_BT_LE_SLEEP_ENABLE`, the default of ESP-Hosted's slave) the controller lines its clock up with the modem's LP timer at 0x600A_E000 (`src/modem_lp_timer.rs`, the C5's block with its arm register at `+0x40`, read off `r_ble_lll_rfmgmt_enable`/`_disable`) and spins until it answers. Without `--ble` the chip's own controller now goes on the world's air through the modelled baseband (`src/ble_bb.rs`, below). The MSPI clock divider (`PCR_MSPI_CLK_CONF`) reads its reset value 3 when no bootloader set it. As the main SoC it runs the Waveshare ESP32-C6-LCD-1.69's factory test and xiaozhi: SPI2 reaches the board phase by phase (`spi_exchange`), I2S0 moves frames through the GDMA (`src/i2s.rs`, the S3's model with its dividers mirrored in from PCR), and the temperature sensor reads about 25 °C.

## BLE on the chip's own controller

The baseband at 0x600A_1000 (`src/ble_bb.rs`, shared with the C5) runs the schedule items the
controller of ESP-IDF v5.5's `libble_app` builds, read off its object files (`r_ble_lll_sched_*`,
`r_ble_phy_isr`, `r_ble_lll_*_reset_link_state`, `r_ble_lll_get_rxed_buffer`,
`r_ble_lll_get_txed_buffer`, and the controller's own software stand-in for the hardware,
`ble_single_*`): the scheduler's list in SRAM, its start and stop registers, its state at
+0x900/+0x904, the µs clock at +0x924, interrupt source 4, the link state's transmit and
receive cursors over buffer headers, AdvA (and TargetA) put into PDUs by the hardware. ESP-IDF
v5.5's `bleprph` advertises with extended PDUs (ADV_EXT_IND on 37-39, AUX_ADV_IND on a secondary
channel at 2M) and takes a connection from the world's central (AUX_CONNECT_REQ, AUX_CONNECT_RSP,
peripheral connection events, GATT discovery and reads); a NimBLE observer's scan windows hear
the world's advertisers (proofs `bleprph-own`, `ble-scan-own` of the ESP32-C6-LCD-1.69).
`--ble` still puts the packet-level controller in place of the chip's own.

## Known discrepancies

- BLE baseband (`src/ble_bb.rs`), **guesses**: ST1 bit 3 as "item ended" and the raw status
  registers; that an item runs late rather than being skipped when its start has passed (ST0
  bit 21 is never raised) and that the next item cuts a scan window short; the AuxPtr offset
  of each primary channel from item +20 bits 23:16 (30 µs units); that a secondary channel's
  item sends the buffer after the head (AUX_ADV_IND) and answers with the one after that;
  where SN and NESN live (kept by the model per link state and access address), the MD, SN
  and NESN bits written into the sent buffer's header, the empty PDU's RSSI left in the
  cursor's buffer, link state +24 as the time of the event's first PDU from the central, and
  receive buffer +24 as the item's state machine. Not modelled: active scanning, initiating and
  the central role, encryption, LE Coded, the per-packet interrupts (ST0 bits 27, 28), DTM.
- The PHY calibrations of the C6 and C5 that wait on the modem block (`+0x418`, `+0x808..0x814`) are
  answered as done at once and their results read zero; what they measure is not documented.
- BLE on the chip's own controller (the C5's too): it runs on a reverse-engineered baseband model;
  active scanning, the central role, encryption, LE Coded and per-packet interrupts are not
  modelled, and several of its write-backs are guesses (listed above).
- The LP timer is taken to be the C5's block with its arm register one word further, as its
  controller writes it.

## Correctness

Evidence by [level](../../../CONTRIBUTING.md#evidence-levels), after the audit (December 2026); risks in [risks.md](../../../docs/audit/risks.md):

- E5 (manual): lockstep as a co-processor (P4 + C6).
- E5 (manual): every proof of this SoC repeated byte for byte, again, as a branch and from a snapshot saved at a random time and loaded in a new process (`regress.py --twice same+branch+snapshot`, WP3); the exact knobs on its share of 24 proofs on all seven SoCs (`--twice env:...`) ([CONTRIBUTING](../../../CONTRIBUTING.md#determinism)); `crates/m5emu/tests/snapshot.rs` at three points on the C6-Touch-LCD-1.54 and as the P4-WIFI6-Touch-LCD-4B's co-processor.
- E4: 57 proofs ran on it, 24 of them as a co-processor (45 with console checks, 49 with a golden picture). Blocks reached through a model (proofs): ASSIST_DEBUG 57, CACHE 57, GDMA 57, I2C_ANA_MST 57, INTMTX 57, INTPRI 57, IO_MUX 57, LP_AON/LP_UART/LP_I2C/LP_WDT 57, PCR 57, PMU/LP_CLKRST/EFUSE/LP_TIMER 57, SPI1 57, SYSTIMER 57, TIMG0 57, TIMG1 57, UART0 57, USB_SERIAL_JTAG 57, APB_SARADC 55, LP_IO/LP_I2C_ANA/LPPERI/LP_ANA_PERI 55, SHA 55, GPIO 54, SPI0 54, MODEM_BB 47, WIFI_MAC 45, I2C0 27, I2S 26, SPI2 26, HINF 24, SLC 24, SLCHOST 24, 0x600a1000 15, 0x600ae000 15, IEEE802154 15, MODEM_SYSCON 15, LEDC 10, AES 4, RMT 2. Blocks without a model (register RAM): HP_APM 57, HP_SYSTEM 57, I2C_ANA_MST 57, LP_AON/LP_UART/LP_I2C/LP_WDT 57, LP_IO/LP_I2C_ANA/LPPERI/LP_ANA_PERI 57, LP_TEE/LP_APM/OTP_DEBUG 57, MODEM_SYSCON 57, PMU/LP_CLKRST/EFUSE/LP_TIMER 57, 0x600ad000 48, 0x600a2000 45, 0x600a7000 45, 0x600a8000 45, 0x600a5000 43, 0x600a6000 4. Recorded by `scripts/regress.py --coverage` ([coverage](../../../docs/coverage.json)).
- E3: 69 tests (802.15.4 radio 17, BLE 11, pins, SPI routes, WiFi, net).
- E1: 9 guesses in the code; the BLE baseband is reverse-engineered (its guesses under Known discrepancies).
- E3 (WP1): the register truth test (`tests/regtruth.rs`): 1937 registers its models handle against the esp-pacs SVD with ESP-IDF's access types (`src/regspec.txt`), the differences that stay listed with their reasons in `tests/regtruth.known` ([summary](../../../docs/audit/regtruth.md)); the RTC and timer-group watchdogs bite.
- E3 (robustness): `tests/register_fuzz.rs`, random register traffic into the peripherals; the GDMA walks of SPI2, AES and I2S are `esp_periph`'s (owner bit and write-back as the TRM says, errors instead of completions, bounded).

## Datasheets

- [Datasheet](https://www.espressif.com/sites/default/files/documentation/esp32-c6_datasheet_en.pdf)
- [Technical reference manual (register map)](https://www.espressif.com/sites/default/files/documentation/esp32-c6_technical_reference_manual_en.pdf)
- [Product page](https://www.espressif.com/en/products/socs/esp32-c6)

## Reference drivers

- [esp-idf: components/soc/esp32c6](https://github.com/espressif/esp-idf/tree/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32c6) (register headers, soc_caps.h)
- [esp-rs/esp-hal: esp-metadata/devices](https://github.com/esp-rs/esp-hal/tree/c2a815462da3d8a1091ca64a7fc6fca7c4aad1a8/esp-metadata/devices) (per-chip peripheral metadata)
- [espressif/qemu: hw/riscv/esp32c6.c](https://github.com/espressif/qemu/blob/093b0c343e5457f16ead57d89cf2a75361cf3acf/hw/riscv/esp32c6.c) (a working machine model)
- [espressif/esp-hosted-mcu](https://github.com/espressif/esp-hosted-mcu/blob/d064eadda3c4d9395d65ecc952affd87d395f68c/README.md)

## Devices using it (20 families, 21 variants)

[espressif/esp32_p4_function_ev_board](../../../devices/espressif/src/esp32_p4_function_ev_board), [m5stack/corep4x](../../../devices/m5stack/src/corep4x), [m5stack/tab5](../../../devices/m5stack/src/tab5), [guition/jc1060p470](../../../devices/guition/src/jc1060p470), [micimike/nest_mini_drop_in](../../../devices/micimike/src/nest_mini_drop_in), [waveshare/esp32_c6_epaper_1_54](../../../devices/waveshare/src/esp32_c6_epaper_1_54), [waveshare/esp32_c6_lcd_0_85](../../../devices/waveshare/src/esp32_c6_lcd_0_85), [waveshare/esp32_c6_lcd_1_69](../../../devices/waveshare/src/esp32_c6_lcd_1_69), [waveshare/esp32_c6_touch_amoled_1_32](../../../devices/waveshare/src/esp32_c6_touch_amoled_1_32), [waveshare/esp32_c6_touch_amoled_1_43](../../../devices/waveshare/src/esp32_c6_touch_amoled_1_43), [waveshare/esp32_c6_touch_amoled_1_8](../../../devices/waveshare/src/esp32_c6_touch_amoled_1_8), [waveshare/esp32_c6_touch_amoled_2_06](../../../devices/waveshare/src/esp32_c6_touch_amoled_2_06), [waveshare/esp32_c6_touch_amoled_2_16](../../../devices/waveshare/src/esp32_c6_touch_amoled_2_16), [waveshare/esp32_c6_touch_lcd_1_54](../../../devices/waveshare/src/esp32_c6_touch_lcd_1_54), [waveshare/esp32_c6_touch_lcd_1_83](../../../devices/waveshare/src/esp32_c6_touch_lcd_1_83), [waveshare/esp32_c6_touch_lcd_2_8](../../../devices/waveshare/src/esp32_c6_touch_lcd_2_8), [waveshare/esp32_p4_86_panel](../../../devices/waveshare/src/esp32_p4_86_panel), [waveshare/esp32_p4_nano](../../../devices/waveshare/src/esp32_p4_nano), [waveshare/esp32_p4_wifi6_touch_lcd](../../../devices/waveshare/src/esp32_p4_wifi6_touch_lcd), [waveshare/esp32_p4_wifi6_touch_lcd_3_5](../../../devices/waveshare/src/esp32_p4_wifi6_touch_lcd_3_5)
