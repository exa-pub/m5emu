# ESP32-S3

Espressif SoC.

## For the model

- m5emu models it in this crate ([src](src)); the M5Stack CoreS3 runs on it. The research found it on 111 of 121 good boards.
- Dual-core Xtensa (LX7 per datasheet), up to 240 MHz ([toolchain](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/tools/cmake/toolchain-esp32s3.cmake#L1), [Kconfig.cpu](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/esp_system/port/soc/esp32s3/Kconfig.cpu#L13-L16), [soc_caps.h](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32s3/include/soc/soc_caps.h#L145)).
- Wi-Fi 4 + BLE (no Bluetooth Classic), SDMMC host ([soc_caps.h](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32s3/include/soc/soc_caps.h#L35-L62), [BLE](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32s3/include/soc/soc_caps.h#L493)).
- BLE: the link controller at 0x6003_1000 is the C3's (`esp_soc::ble::lc`, the same core and the same ROM code: `r_rwip_time_get`, `r_emi_get_mem_addr_by_offset` and `em_base_reg_lut` agree byte for byte). ESP-IDF's controller runs on it: its clock, timers, advertising, scanning (the world's peers, `world ble ...`) and connections: as a peripheral (slave events, control structure format 3, with the world's link-layer central: `ble connect|discover|read` without `--ble`) and as a central (initiating, format 14, and master events, format 2, with a world peer: proof `cores3/blecent`). `--ble` with the application's ELF replaces the controller at its VHCI by the packet-level model, which connects to the world's central.
- UHCI0 (0x6001_4000), receive side only: attached to a UART (`UHCI_CONF0` UARTn_CE) it takes what that UART receives into the GDMA IN channel of peripheral 2 and ends a packet (SUC_EOF) once the line has been idle for `UART_RX_IDLE_THRHD` bit times (reset value 256) ([uhci_struct.h](https://github.com/espressif/esp-idf/blob/03be619ec6197632c9344763bcfb13c700c1e4d9/components/soc/esp32s3/register/soc/uhci_struct.h), [uart_reg.h](https://github.com/espressif/esp-idf/blob/03be619ec6197632c9344763bcfb13c700c1e4d9/components/soc/esp32s3/register/soc/uart_reg.h#L1132-L1143), [gdma_channel.h](https://github.com/espressif/esp-idf/blob/03be619ec6197632c9344763bcfb13c700c1e4d9/components/soc/esp32s3/include/soc/gdma_channel.h)); its own TX path, separators and packet header are not modelled. This is how 78/uart-uhci (the ML307's driver in xiaozhi) receives.
- WiFi MAC timers (block 0x6003_5000): the µs counter `hal_now` reads, the TSF, the TBTT interrupt and the four TSF timers (`MacPmTimers`, read off libpp's `hal_set_sta_tbtt` and `tsf_hal_*`). ESP-IDF's BLE/WiFi coexistence starts its WiFi slices on the TBTT interrupt. Guesses: the interrupt comes its early time (0x6003_5030 bits 31:16) before the TBTT; one TSF serves every TSF index; a timer fires once per arming.

## Known discrepancies

- ESP32-S3: LEDC fades are not modelled: a pin whose duty is faded carries no PWM signal for the
  board.
- ESP32-S3: reserved addresses of the peripheral bus (between the last register block and RTC FAST
  memory, and up to 0x6100_0000) read 0 and drop writes instead of raising an exception: the mask
  ROM polls a UART there when firmware set its console to none, and that firmware runs on the chip
  (a guess at what the bus does).
- ESP32-S3 LCD_CAM in i80 (8080) mode: the cycles of a transaction's dummy phase are taken to strobe
  nothing a panel latches; a board's i80 bus has 8 data lines (16-bit panels are not modelled). The
  transaction's words reach the panel when it starts; TRANS_DONE follows after its cycles at the
  pixel clock.
- ESP32-S3 PSRAM: the die answers only its own line mode's ID probe (quad read-ID 9Fh, octal
  mode-register read) when the part number in the device's description says which it is (R2: quad;
  R8, R8V, R16V: octal) or its `chip.psram` does; the other probe reads all ones (a guess at
  floating lines). A description that names neither answers both.
- ESP32-S3: a store to the mask ROM changes nothing and raises no exception (inferred from esp-dsp,
  which rewrites the ROM's FFT table in place on every S3; the TRM does not say).
- LCD_CAM: an always-out i80 data phase on a GDMA descriptor ring (the HUB75 drivers) streams at the
  pixel clock in steps of at least 512 words, so its descriptor interrupts come up to a step late,
  and with the channel stopped the lines are taken to hold.
- The octal flash of `flash = "octal"` devices answers MXIC's OPI commands.
- Timing is an estimate, not a measurement: the cost of a cache miss is derived from the SPI clock
  and read mode the firmware programs, and both CPUs share one cache model and wait for each other's
  misses. The ICache is modelled, the DCache is taken to have 8 ways, cache maintenance (invalidate,
  write-back) leaves the models' contents alone, and misses do not queue behind each other or behind
  DMA. `--timing ideal` switches it off.
- The MAC's TBTT interrupt comes its early time before the TBTT (a guess), and its TSF timers
  compare with the low 32 bits of the one TSF the model keeps.
- BLE on the chip's own controller (the C3's too): that the core hops 37, 38, 39 from one scan
  window to the next and the active-scan flag are inferred, not read from the ROM; in a connection,
  that the core listens for twice the window field is inferred from what the ROM does not do (its
  sequence numbers in TXRXCNTL, TXDESCPTR moving on acknowledgement, the done bit, the CSA #2 select
  bit and SN_ERR for a repeated PDU are the BLE 5.0 core's registers as RivieraWaves' headers
  describe them); as a central, that the core answers only its target's connectable PDU and moves
  the CONNECT_IND's WinOffset on by the time since the event's start (rounded as software rounds)
  are inferred too. A PDU that acknowledges nothing is not flagged NESN_ERR on the S3 and C3.
- BLE encryption (pairing) on the chip's own controller is not modelled.

## Correctness

Evidence by [level](../../../CONTRIBUTING.md#evidence-levels), after the audit (December 2026); risks in [risks.md](../../../docs/audit/risks.md):

- E5 (manual): lockstep on UIFlow2 for the CoreS3.
- E5 (manual): every proof of this SoC repeated byte for byte, again, as a branch and from a snapshot saved at a random time and loaded in a new process (`regress.py --twice same+branch+snapshot`, WP3); the exact knobs on its share of 24 proofs on all seven SoCs (`--twice env:...`) ([CONTRIBUTING](../../../CONTRIBUTING.md#determinism)); `crates/m5emu/tests/snapshot.rs` at three points on the SenseCAP Watcher.
- E5 (manual, nightly): its CPU against Espressif's QEMU, 10^6 instructions (`-cpu esp32s3`, without the FPU and the PIE), see [xtensa-lx7](../../core/xtensa-lx7/README.md#correctness) and [oracle.md](../../../docs/audit/oracle.md).
- E4: 309 proofs ran on it (194 with console checks, 266 with a golden picture). Blocks reached through a model (proofs): EFUSE 309, EXTMEM 309, GPIO 309, I2C_MST 309, INTERRUPT 309, IO_MUX 309, RTC 309, SHA 309, SPI0 309, SPI1 309, SYSTEM 309, SYSTIMER 309, TIMG0 309, UART0 309, UART1 309, USB_SERIAL_JTAG 309, WDEV 309, TIMG1 306, GDMA 290, FE 223, WIFI_MAC 223, WIFI_MAC2 220, I2S0 214, I2C0 194, LEDC 161, SPI3 125, SPI2 123, I2C1 112, I2S1 91, RMT 80, LCD_CAM 78, SDMMC 43, 0x60031000 24, USB_WRAP 18, USB_OTG 17, AES 10, RSA 1, UART2 1. Blocks without a model (register RAM): APB_CTRL 309, APB_SARADC 309, ASSIST_DEBUG 309, BB 309, FE 309, FE2 309, NRX 309, SENSITIVE 309, BT 223, UHCI0 11, 0x60042000 1. Recorded by `scripts/regress.py --coverage` ([coverage](../../../docs/coverage.json)).
- E3: 207 unit and integration tests: the bus (`src/bus/tests.rs`), GDMA (`dma_tests.rs`, registers cited), cache, machine, pins, timers.
- E1: 10 guesses in the code and 21 entries naming the S3 in the README's known discrepancies.
- E3 (WP1): the register truth test (`tests/regtruth.rs`): 2436 registers its models handle against the esp-pacs SVD with ESP-IDF's access types (`src/regspec.txt`), the differences that stay listed with their reasons in `tests/regtruth.known` ([summary](../../../docs/audit/regtruth.md)); the RTC and timer-group watchdogs bite.
- E3 (robustness): `tests/register_fuzz.rs`, random register traffic into the peripherals (found the WiFi TX queue address underflow).
- Gaps: caches are timing only ([R17](../../../docs/audit/risks.md#r17)).

## Datasheets

- [Datasheet](https://www.espressif.com/sites/default/files/documentation/esp32-s3_datasheet_en.pdf)
- [Technical reference manual (register map)](https://www.espressif.com/sites/default/files/documentation/esp32-s3_technical_reference_manual_en.pdf)
- [Product page](https://www.espressif.com/en/products/socs/esp32-s3)

## Reference drivers

- [esp-idf: components/soc/esp32s3](https://github.com/espressif/esp-idf/tree/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32s3) (register headers, soc_caps.h)
- [esp-rs/esp-hal: esp-metadata/devices](https://github.com/esp-rs/esp-hal/tree/c2a815462da3d8a1091ca64a7fc6fca7c4aad1a8/esp-metadata/devices) (per-chip peripheral metadata)
- [espressif/qemu: hw/xtensa/esp32s3.c](https://github.com/espressif/qemu/blob/093b0c343e5457f16ead57d89cf2a75361cf3acf/hw/xtensa/esp32s3.c) (a working machine model)

## Devices using it (121 families, 137 variants)

[espressif/esp32_s3_box](../../../devices/espressif/src/esp32_s3_box), [espressif/esp32_s3_box_3](../../../devices/espressif/src/esp32_s3_box_3), [espressif/esp32_s3_box_lite](../../../devices/espressif/src/esp32_s3_box_lite), [espressif/esp32_s3_korvo_1](../../../devices/espressif/src/esp32_s3_korvo_1), [espressif/esp32_s3_korvo_2](../../../devices/espressif/src/esp32_s3_korvo_2), [espressif/esp32_s3_lcd_ev_board](../../../devices/espressif/src/esp32_s3_lcd_ev_board), [espressif/esp_vocat](../../../devices/espressif/src/esp_vocat), [espressif/sparkbot](../../../devices/espressif/src/sparkbot), [m5stack/atom_echos3r](../../../devices/m5stack/src/atom_echos3r), [m5stack/atoms3r_cam_m12_echo_base](../../../devices/m5stack/src/atoms3r_cam_m12_echo_base), [m5stack/atoms3r_echo_base](../../../devices/m5stack/src/atoms3r_echo_base), [m5stack/atoms3r_echo_pyramid](../../../devices/m5stack/src/atoms3r_echo_pyramid), [m5stack/chain_captain](../../../devices/m5stack/src/chain_captain), [m5stack/cores3](../../../devices/m5stack/src/cores3), [m5stack/stackchan](../../../devices/m5stack/src/stackchan), [m5stack/sticks3](../../../devices/m5stack/src/sticks3), [m5stack/stopwatch](../../../devices/m5stack/src/stopwatch), [espressif/esp32_s3_eye](../../../devices/espressif/src/esp32_s3_eye), [m5stack/atoms3_echo_base](../../../devices/m5stack/src/atoms3_echo_base), [m5stack/cardputer](../../../devices/m5stack/src/cardputer), [alientek/atk_dnesp32s3](../../../devices/alientek/src/atk_dnesp32s3), [alientek/atk_dnesp32s3_box](../../../devices/alientek/src/atk_dnesp32s3_box), [alientek/atk_dnesp32s3_box0](../../../devices/alientek/src/atk_dnesp32s3_box0), [alientek/atk_dnesp32s3_box2](../../../devices/alientek/src/atk_dnesp32s3_box2), [alientek/atk_dnesp32s3_box3](../../../devices/alientek/src/atk_dnesp32s3_box3), [alientek/atk_dnesp32s3m](../../../devices/alientek/src/atk_dnesp32s3m), [assistant_core/box_1_83_2mic](../../../devices/assistant_core/src/box_1_83_2mic), [assistant_core/box_2_0_touch](../../../devices/assistant_core/src/box_2_0_touch), [chd/esp32_s3_box](../../../devices/chd/src/esp32_s3_box), [chd/esp32_s3_eye](../../../devices/chd/src/esp32_s3_eye), [cyberai/vocat](../../../devices/cyberai/src/vocat), and 90 more: see [the catalog](../../../docs/catalog.md).
