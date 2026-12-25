# ESP32

Espressif's first dual-core SoC with Wi-Fi and Bluetooth. This crate ([src](src)) models it with
its Wi-Fi MAC and its Bluetooth baseband core; the CPU is [xtensa-lx7](../../core/xtensa-lx7) in
its LX6 configuration. The devices built on it are in the [catalog](../../../docs/catalog.md).

## For the model

- Dual-core Xtensa (LX6 per datasheet), up to 240 MHz ([toolchain](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/tools/cmake/toolchain-esp32.cmake#L1), [Kconfig.cpu](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/esp_system/port/soc/esp32/Kconfig.cpu#L13-L16), [SOC_CPU_CORES_NUM](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32/include/soc/soc_caps.h#L158)).
- Wi-Fi 4, Bluetooth Classic + BLE, SDMMC host ([soc_caps.h](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32/include/soc/soc_caps.h#L75-L79), [BT](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32/include/soc/soc_caps.h#L379-L381)).
- Bluetooth: the baseband core at 0x3FF7_1000 (RivieraWaves' dual-mode BT/BLE 4.2 IP) is
  modelled in [btdm](src/btdm/mod.rs) from the mask ROM's link layers (`r_ld_*`, `r_lld_*`,
  `r_ea_*`) and ESP-IDF v5.5's `libbtdm_app`. Its BLE half advertises, scans, initiates and runs
  connections as a slave and as a master on the world's air, its control structures and
  descriptors laid out as RivieraWaves' BLE 4.2 core keeps them
  ([reg_ble_em_cs.h](https://github.com/Yulong007/bk3435_BLEMesh_DesignKit/blob/ee1069fba8a137ccea16c3a1c247ec8972248e24/sdk/plactform/src/include/reg_ble_em_cs.h),
  [reg_ble_em_rx_desc.h](https://github.com/Yulong007/bk3435_BLEMesh_DesignKit/blob/ee1069fba8a137ccea16c3a1c247ec8972248e24/sdk/plactform/src/include/reg_ble_em_rx_desc.h)
  of Beken's BK3435 SDK, the same IP). The BR/EDR half ([bredr.rs](src/btdm/bredr.rs)) runs
  inquiry scan, page scan and the link as a slave, laid out as RivieraWaves' BT core headers have
  it ([reg_em_bt_cs.h](https://github.com/CcrealB/PTN101x/blob/76cf7ce67cdf1fb9c81ca6d8be38d79d1edd544d/rw_ble/Src/ip/bt/import/reg/reg_em_bt_cs.h)).

## Known discrepancies

- Analog bus (ANA, the ROM's `rom_i2c_*`): registers keep what is written; unwritten ones read
  0, on host 1 FFh (what the block answered before); the APLL ends its calibration at once and its
  frequency follows the coefficients with a 40 MHz crystal, whether or not it is powered.
- The mask ROM's download mode loses bytes by itself, as it looks at UART0 and UART1 in turn: here
  about one sync request in nine gets through. That share was not compared with a chip.
- A reset of the CPU alone keeps only the GPIOs, LEDC and MCPWM running, not every peripheral.
- The CRC the RTC controller takes over RTC FAST memory before a deep sleep is taken to be CRC-32.
- I2S: the transmit DMA takes a FIFO's worth (256 bytes) when the transmitter starts, so a
  descriptor's OUT_EOF leads its last frame on the line by that much; when the DMA fetches is not
  documented.
- I2S transmit: the first sample of a frame in memory is taken as the left channel, whatever
  TX_MSB_RIGHT and TX_RIGHT_FIRST say (a guess). PDM transmit and LCD mode, on which the built-in
  DAC depends, put no serial frames on the data pin, so the board's I2S parts get nothing there;
  the I2S-to-DAC path itself is not modelled, only its rate. TX_REMPTY is never raised: esp-hal's
  parallel output waits for it before it starts.
- Not modelled: TWAI, the Ethernet MAC, the touch sensor, the SD/MMC host, SPI slaves, the ADC's DMA mode. An SPI
  transfer takes no time. SRAM1's second address range (0x400A_0000, its words in reverse) is
  memory of its own.
- I2S receive from a TDM source (an ES7210 in TDM): the slots fill 32-bit words two at a time, the
  earlier in the upper half, right channel first in memory — derived from the ESP32-Korvo's
  firmware, not from the TRM.
- RMT: TX_START and MEM_RD_RST act when written and read back 0 (inferred from ESP-IDF's driver,
  which sets TX_START and never clears it).
- Bluetooth core: timing and several register effects are guesses (a register clock sample and
  the resets complete at once, where an event starts and ends, the scan's channel order, how the
  RX interrupt counts, RSSI in dBm, ...), listed in the module docs of [btdm](src/btdm/mod.rs)
  and [bredr.rs](src/btdm/bredr.rs). The world sends the device no SCAN_REQ, so it does not
  answer scans. Not modelled: Bluetooth Classic with the ESP32 as the master (inquiry, page, SSP,
  sniff, SCO).
- Timing is an estimate as on the [S3](../esp32s3/README.md#known-discrepancies), and instruction
  fetch from flash is treated as always cached. `--timing ideal` switches it off (one cycle per
  instruction, all memory equally fast).

## Correctness

Evidence by [level](../../../CONTRIBUTING.md#evidence-levels); risks in
[docs/risks.md](../../../docs/risks.md):

- E5 (manual): lockstep of the JIT against the interpreter on nine ESP32 images
  ([jit.md](../../../docs/jit.md#correctness)) and the Core2's factory test.
- E5 (manual): every proof of this SoC repeats byte for byte, as a branch and from a snapshot
  loaded in a new process (`regress.py --twice same+branch+snapshot`), and with the determinism
  knobs (`--twice env:...`) ([CONTRIBUTING](../../../CONTRIBUTING.md#determinism));
  `crates/m5emu/tests/snapshot.rs` at three points on the Core2 with UIFlow 1.
- E5 (manual, nightly): its CPU against Espressif's QEMU, 10^6 instructions (`-cpu esp32`), see
  [xtensa-lx7](../../core/xtensa-lx7/README.md#qemu-oracle).
- E4: 67 proofs ran on it (54 with console checks, 46 with a golden picture). Blocks reached through a model (proofs): ANA 67, APB_CTRL 67, DPORT 67, EFUSE 67, GPIO 67, I2S0 67, I2S1 67, IO_MUX 67, RTC_CNTL 67, SPI0 67, SPI1 67, TIMG0 67, UART0 67, UART1 67, WDEV 67, TIMG1 64, SHA 60, FE 58, RWBT 58, WIFI_MAC 58, PHYA 43, I2C0 41, SPI3 33, I2C1 23, LEDC 23, FRC_TIMER 17, RMT 16, SPI2 15, AES 8, PWM0 3. Blocks without a model (register RAM): BB 58, FE2 58, NRX 58, BT 48, 0x3ff72000 16. Recorded by `scripts/regress.py --coverage` ([coverage](../../../docs/coverage.json)).
- E3: 62 unit tests (`src/btdm` 10, the rest in the peripheral modules); the register truth test
  (`tests/regtruth.rs`): 2057 registers its models handle against the esp-pacs SVD with
  ESP-IDF's access types (`src/regspec.txt`), the differences that stay in `tests/regtruth.known`;
  the RTC and timer-group watchdogs bite.
- E3 (robustness): `tests/register_fuzz.rs`, random register traffic into the peripherals;
  descriptor addresses wrap at 32 bits.
- E1: 25 guesses in the code, most in the Bluetooth core (`src/btdm`, listed under Known
  discrepancies); unmodelled registers answer from the register description.
- Gaps: lldesc DMA without owner checks.

## Datasheets

- [Datasheet](https://www.espressif.com/sites/default/files/documentation/esp32_datasheet_en.pdf)
- [Technical reference manual (register map)](https://www.espressif.com/sites/default/files/documentation/esp32_technical_reference_manual_en.pdf)
- [Product page](https://www.espressif.com/en/products/socs/esp32)

## Reference drivers

- [esp-idf: components/soc/esp32](https://github.com/espressif/esp-idf/tree/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32) (register headers, soc_caps.h)
- [esp-rs/esp-hal: esp-metadata/devices](https://github.com/esp-rs/esp-hal/tree/c2a815462da3d8a1091ca64a7fc6fca7c4aad1a8/esp-metadata/devices) (per-chip peripheral metadata)
- [espressif/qemu: hw/xtensa/esp32.c](https://github.com/espressif/qemu/blob/093b0c343e5457f16ead57d89cf2a75361cf3acf/hw/xtensa/esp32.c) (a working machine model)
