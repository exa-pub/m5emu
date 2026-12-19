# ESP32

Espressif SoC.

## For the model

- m5emu models it in this crate ([src](src)); the M5Stack Core2, Basic family and StickC run on it.
- Dual-core Xtensa (LX6 per datasheet), up to 240 MHz ([toolchain](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/tools/cmake/toolchain-esp32.cmake#L1), [Kconfig.cpu](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/esp_system/port/soc/esp32/Kconfig.cpu#L13-L16), [SOC_CPU_CORES_NUM](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32/include/soc/soc_caps.h#L158)).
- Wi-Fi 4, Bluetooth Classic + BLE, SDMMC host ([soc_caps.h](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32/include/soc/soc_caps.h#L75-L79), [BT](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32/include/soc/soc_caps.h#L379-L381)).

- Bluetooth: the baseband core at 0x3FF7_1000 (RivieraWaves' dual-mode BT/BLE 4.2 IP, BR/EDR
  registers from 0x000, BLE from 0x200, exchange memory at 0x3FFB_0000) is modelled in
  [btdm](src/btdm/mod.rs) from the mask ROM's link layers (`r_ld_*`, `r_lld_*`, `r_ea_*`) and
  ESP-IDF v5.5's `libbtdm_app`: clock, interrupts, timers, modem sleep, and the BLE half's event
  table, which advertises on the world's air, scans it, initiates and runs connections as a slave
  and as a master. The control structures and descriptors are laid out as RivieraWaves' BLE 4.2
  core keeps them ([reg_ble_em_cs.h](https://github.com/Yulong007/bk3435_BLEMesh_DesignKit/blob/ee1069fba8a137ccea16c3a1c247ec8972248e24/sdk/plactform/src/include/reg_ble_em_cs.h),
  [reg_ble_em_rx_desc.h](https://github.com/Yulong007/bk3435_BLEMesh_DesignKit/blob/ee1069fba8a137ccea16c3a1c247ec8972248e24/sdk/plactform/src/include/reg_ble_em_rx_desc.h) of Beken's BK3435 SDK: the same IP, with the
  receive threshold in LINK and the fields from SYNCWL two bytes lower), checked against the
  structures the controller builds. The BR/EDR half ([btdm/bredr.rs](src/btdm/bredr.rs)) runs
  the frames the link driver puts into the same event table (control structures of 102 bytes
  from EM 0x1DEE, read off `ld_pscan_em_init`, `ld_pscan_frm_cbk` and `ld_iscan_frm_cbk` and
  laid out as RivieraWaves' BT core headers have them,
  [reg_em_bt_cs.h](https://github.com/CcrealB/PTN101x/blob/76cf7ce67cdf1fb9c81ca6d8be38d79d1edd544d/rw_ble/Src/ip/bt/import/reg/reg_em_bt_cs.h)):
  inquiry scan (the FHS and EIR answer), page scan (the master's FHS and the sync time) and the
  link as a slave, against the world's phone (docs/world.md, step 14). The ESP32 as a BR/EDR
  master (inquiry, page) is not modelled yet.

## Correctness

Evidence by [level](../../../docs/audit/evidence.md#levels), after the audit (December 2026); risks in [risks.md](../../../docs/audit/risks.md):

- E5 (manual): lockstep of the JIT against the interpreter on nine ESP32 images ([jit.md](../../../docs/jit.md#correctness)) and the Core2's factory test (WP2).
- E5 (manual): every proof of this SoC repeated byte for byte, again, as a branch and from a snapshot saved at a random time and loaded in a new process (`regress.py --twice same+branch+snapshot`, WP3); the exact knobs on its share of 24 proofs on all seven SoCs (`--twice env:...`) ([CONTRIBUTING](../../../CONTRIBUTING.md#determinism)); `crates/m5emu/tests/snapshot.rs` at three points on the Core2 with UIFlow 1.
- E5 (manual, nightly): its CPU against Espressif's QEMU, 10^6 instructions (`-cpu esp32`), see [xtensa-lx7](../../core/xtensa-lx7/README.md#correctness) and [oracle.md](../../../docs/audit/oracle.md).
- E4: 59 proofs ran on it (36 with console checks, 38 with a golden picture). Register blocks they reached through a model, with the number of proofs: ANA 59, APB_CTRL 59, DPORT 59, EFUSE 59, GPIO 59, I2S0 59, I2S1 59, IO_MUX 59, RTC_CNTL 59, SPI0 59, SPI1 59, TIMG0 59, UART0 59, UART1 59, WDEV 59, TIMG1 56, SHA 52, FE 51, RWBT 51, WIFI_MAC 51, PHYA 42, I2C0 36, SPI3 26, I2C1 22, LEDC 20, FRC_TIMER 17, RMT 16, SPI2 14, AES 8, PWM0 3. Blocks without a model they accessed (register RAM): BB 51, FE2 51, NRX 51, BT 41, 0x3ff72000 10. From each proof's run, recorded by `scripts/regress.py --coverage` ([coverage](../../../docs/coverage.json)).
- E3: 62 unit tests (`src/btdm` 10, the rest in the peripheral modules); integration tests: `tests/regtruth.rs`, `tests/register_fuzz.rs`.
- E1: 25 guesses in the code, most in the Bluetooth core (`src/btdm`, listed in the README's known discrepancies); unmodelled registers answer from the register description.
- E3 (WP1): the register truth test (`tests/regtruth.rs`): 2057 registers its models handle against the esp-pacs SVD with ESP-IDF's access types (`src/regspec.txt`), the differences that stay listed with their reasons in `tests/regtruth.known` ([summary](../../../docs/audit/regtruth.md)); the RTC and timer-group watchdogs bite.
- E3 (robustness): `tests/register_fuzz.rs`, random register traffic into the peripherals; descriptor addresses wrap at 32 bits.
- Gaps: lldesc DMA without owner checks ([R5](../../../docs/audit/risks.md#r5)).

## Datasheets

- [Datasheet](https://www.espressif.com/sites/default/files/documentation/esp32_datasheet_en.pdf)
- [Technical reference manual (register map)](https://www.espressif.com/sites/default/files/documentation/esp32_technical_reference_manual_en.pdf)
- [Product page](https://www.espressif.com/en/products/socs/esp32)

## Reference drivers

- [esp-idf: components/soc/esp32](https://github.com/espressif/esp-idf/tree/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32) (register headers, soc_caps.h)
- [esp-rs/esp-hal: esp-metadata/devices](https://github.com/esp-rs/esp-hal/tree/c2a815462da3d8a1091ca64a7fc6fca7c4aad1a8/esp-metadata/devices) (per-chip peripheral metadata)
- [espressif/qemu: hw/xtensa/esp32.c](https://github.com/espressif/qemu/blob/093b0c343e5457f16ead57d89cf2a75361cf3acf/hw/xtensa/esp32.c) (a working machine model)

## Devices using it (10 families, 12 variants)

[espressif/esp32_korvo](../../../devices/espressif/src/esp32_korvo), [m5stack/atom_echo](../../../devices/m5stack/src/atom_echo), [m5stack/atommatrix_echo_base](../../../devices/m5stack/src/atommatrix_echo_base), [m5stack/core2](../../../devices/m5stack/src/core2), [diy/bread_compact_esp32](../../../devices/diy/src/bread_compact_esp32), [raspiaudio/mangacast](../../../devices/raspiaudio/src/mangacast), [raspiaudio/muse_luxe](../../../devices/raspiaudio/src/muse_luxe), [raspiaudio/muse_proto](../../../devices/raspiaudio/src/muse_proto), [waveshare/esp32_touch_lcd_3_5](../../../devices/waveshare/src/esp32_touch_lcd_3_5), [wdmomo/esp32_cgc](../../../devices/wdmomo/src/esp32_cgc)
