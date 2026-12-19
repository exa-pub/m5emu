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

## Known discrepancies

- ESP32 analog bus (ANA, the ROM's `rom_i2c_*`): registers keep what is written; unwritten ones read
  0, on host 1 FFh (what the block answered before); the APLL ends its calibration at once and its
  frequency follows the coefficients with a 40 MHz crystal, whether or not it is powered.
- ESP32 I2S: the transmit DMA takes a FIFO's worth (256 bytes) when the transmitter starts, so a
  descriptor's OUT_EOF leads its last frame on the line by that much; when the DMA fetches is not
  documented.
- ESP32 RMT: TX_START and MEM_RD_RST act when written and read back 0 (inferred from ESP-IDF's
  driver, which sets TX_START and never clears it).
- I2S receive from a TDM source (an ES7210 in TDM): the slots fill 32-bit words two at a time, the
  earlier in the upper half, right channel first in memory — derived from the ESP32-Korvo's
  firmware, not from the TRM.
- Bluetooth core (0x3FF71000), read off the mask ROM's link layers and ESP-IDF's controller library,
  with these guesses: a register clock sample (SLOTCLK bit 31) and the resets complete at once; the
  BLE half counts the same clock as the BR/EDR half; the gross timer counts 16-slot units; in deep
  sleep the native clock keeps counting and the software's correction on waking is not applied; the
  low-power clock ignores the divider's fractional part; an event table entry runs at the start of
  its slot (a connection event FCNTOFFSET µs into it) and is marked done (status 2) after it;
  advertising PDUs follow each other ADVTIM µs apart and the event ends 150 µs after the last one's
  receive window; a scan hops 37, 38, 39 from window to window; the RX interrupt comes every
  CS+4[15:12] PDUs and CS+0x54 counts the event's PDUs; a receive descriptor's RSSI is in dBm. In a
  connection the core takes a PDU's time 40 µs after its first bit, opens a slave's window 33 µs
  after the event's start, sets MD when the transmit descriptor links to another one not yet done,
  and as an initiator moves WINOFFSET on by the 1.25 ms units from the event's start to the
  CONNECT_IND's end, rounded up; an initiator under filter policy 1 (the accept list) answers
  nobody. The world sends the device no SCAN_REQ, so it does not answer scans. BR/EDR: the clock
  interrupt comes once a slot; a frame ends (its interrupt) on the slot boundary after its last
  packet; a slave listens BITOFF µs into its native slot, the receive window centred there; the core
  fills the native clock into the inquiry response's FHS; an event table entry is taken when its
  frame starts and marked skipped (SKET) when the radio is busy; the RX interrupt follows TXRXCNTL's
  RXTHR as on RivieraWaves' 10.x core; the link's ARQ state is kept by the model.
- Timing is an estimate, not a measurement: the cost of a cache miss is derived from the SPI clock
  and read mode the firmware programs, and both CPUs share one cache model and wait for each other's
  misses. Instruction fetch from flash is treated as always cached. `--timing ideal` switches it off
  (one cycle per instruction, all memory equally fast).
- Not modelled: Bluetooth Classic with the ESP32 as the master (inquiry, page, SSP, sniff, SCO).

## Correctness

Evidence by [level](../../../CONTRIBUTING.md#evidence-levels), after the audit (December 2026); risks in [risks.md](../../../docs/audit/risks.md):

- E5 (manual): lockstep of the JIT against the interpreter on nine ESP32 images ([jit.md](../../../docs/jit.md#correctness)) and the Core2's factory test (WP2).
- E5 (manual): every proof of this SoC repeated byte for byte, again, as a branch and from a snapshot saved at a random time and loaded in a new process (`regress.py --twice same+branch+snapshot`, WP3); the exact knobs on its share of 24 proofs on all seven SoCs (`--twice env:...`) ([CONTRIBUTING](../../../CONTRIBUTING.md#determinism)); `crates/m5emu/tests/snapshot.rs` at three points on the Core2 with UIFlow 1.
- E5 (manual, nightly): its CPU against Espressif's QEMU, 10^6 instructions (`-cpu esp32`), see [xtensa-lx7](../../core/xtensa-lx7/README.md#correctness) and [oracle.md](../../../docs/audit/oracle.md).
- E4: 59 proofs ran on it (36 with console checks, 38 with a golden picture). Blocks reached through a model (proofs): ANA 59, APB_CTRL 59, DPORT 59, EFUSE 59, GPIO 59, I2S0 59, I2S1 59, IO_MUX 59, RTC_CNTL 59, SPI0 59, SPI1 59, TIMG0 59, UART0 59, UART1 59, WDEV 59, TIMG1 56, SHA 52, FE 51, RWBT 51, WIFI_MAC 51, PHYA 42, I2C0 36, SPI3 26, I2C1 22, LEDC 20, FRC_TIMER 17, RMT 16, SPI2 14, AES 8, PWM0 3. Blocks without a model (register RAM): BB 51, FE2 51, NRX 51, BT 41, 0x3ff72000 10. Recorded by `scripts/regress.py --coverage` ([coverage](../../../docs/coverage.json)).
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
