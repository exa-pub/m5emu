# ESP32-S3

Espressif's dual-core Xtensa SoC with Wi-Fi and BLE, the SoC most boards here are built on. This
crate ([src](src)) models it, the CPU being [xtensa-lx7](../../core/xtensa-lx7); the devices are
in the [catalog](../../../docs/catalog.md).

## For the model

- Dual-core Xtensa (LX7 per datasheet), up to 240 MHz ([toolchain](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/tools/cmake/toolchain-esp32s3.cmake#L1), [Kconfig.cpu](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/esp_system/port/soc/esp32s3/Kconfig.cpu#L13-L16), [soc_caps.h](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32s3/include/soc/soc_caps.h#L145)).
- Wi-Fi 4 + BLE (no Bluetooth Classic), SDMMC host ([soc_caps.h](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32s3/include/soc/soc_caps.h#L35-L62), [BLE](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32s3/include/soc/soc_caps.h#L493)).
- BLE: the link controller at 0x6003_1000 is the C3's (`esp_soc::ble::lc`, the same core and
  the same ROM code). ESP-IDF's controller runs on it with the world's peers: advertising,
  scanning, and connections as a peripheral and as a central. `--ble` with the application's ELF
  replaces the controller at its VHCI by the packet-level model.
- UHCI0 (0x6001_4000), receive side only (`periph::UhciRx`): attached to a UART, it takes what
  the UART receives into a GDMA IN channel and ends a packet once the line has been idle
  ([uhci_struct.h](https://github.com/espressif/esp-idf/blob/03be619ec6197632c9344763bcfb13c700c1e4d9/components/soc/esp32s3/register/soc/uhci_struct.h), [uart_reg.h](https://github.com/espressif/esp-idf/blob/03be619ec6197632c9344763bcfb13c700c1e4d9/components/soc/esp32s3/register/soc/uart_reg.h#L1132-L1143), [gdma_channel.h](https://github.com/espressif/esp-idf/blob/03be619ec6197632c9344763bcfb13c700c1e4d9/components/soc/esp32s3/include/soc/gdma_channel.h)).
- WiFi MAC timers (block 0x6003_5000, `periph::MacPmTimers`): the TSF, the TBTT interrupt and
  the TSF timers, on which ESP-IDF's BLE/WiFi coexistence starts its WiFi slices.

## Known discrepancies

- LEDC fades are not modelled: a pin whose duty is faded carries no PWM signal for the board.
- Reserved addresses of the peripheral bus (between the last register block and RTC FAST memory,
  and up to 0x6100_0000) read 0 and drop writes instead of raising an exception (a guess: the
  mask ROM polls a UART there when firmware set its console to none, and works on the chip).
- LCD_CAM in i80 (8080) mode: the cycles of a transaction's dummy phase are taken to strobe
  nothing a panel latches; a board's i80 bus has 8 data lines (16-bit panels are not modelled).
  The transaction's words reach the panel when it starts; TRANS_DONE follows after its cycles at
  the pixel clock. An always-out data phase on a GDMA descriptor ring (the HUB75 drivers) streams
  at the pixel clock in steps of at least 512 words, so its descriptor interrupts come up to a
  step late, and with the channel stopped the lines are taken to hold.
- PSRAM: the die answers only its own line mode's ID probe (quad read-ID 9Fh, octal
  mode-register read) when the part number in the device's description says which it is (R2:
  quad; R8, R8V, R16V: octal) or its `chip.psram` does; the other probe reads all ones (a guess at
  floating lines). A description that names neither answers both.
- The octal flash of `flash = "octal"` devices answers MXIC's OPI commands.
- A store to the mask ROM changes nothing and raises no exception (inferred from esp-dsp, which
  rewrites the ROM's FFT table on every S3).
- Timing is an estimate: the cost of a cache miss is derived from the SPI clock
  and read mode the firmware programs, and both CPUs share one cache model and wait for each
  other's misses. The DCache is taken to have 8 ways, cache maintenance
  (invalidate, write-back) leaves the models' contents alone, and misses do not queue behind each
  other or behind DMA. `--timing ideal` switches it off.
- WiFi MAC timers, guesses: the TBTT interrupt comes its early time (0x6003_5030 bits 31:16)
  before the TBTT; one TSF serves every TSF index, and the TSF timers compare with its low 32
  bits; a timer fires once per arming.
- LCD_CAM in RGB mode: the shift a DMA restart inside a frame causes is a guess.
- BLE on the chip's own controller (the C3's too): the clock counts on through a modem sleep; the scan's channel order, the active-scan
  flag, how long a connection event listens, and a central's choice of PDU and WinOffset are
  inferred, not read from the ROM (listed in [lc.rs](../../core/esp-soc/src/ble/lc.rs)); a PDU
  that acknowledges nothing is not flagged NESN_ERR; encryption (pairing) is not modelled.

## Correctness

Evidence by [level](../../../CONTRIBUTING.md#evidence-levels); risks in
[docs/risks.md](../../../docs/risks.md):

- E5 (manual): lockstep on UIFlow2 for the CoreS3.
- E5 (manual): every proof of this SoC repeats byte for byte, as a branch and from a snapshot
  loaded in a new process (`regress.py --twice same+branch+snapshot`), and with the determinism
  knobs (`--twice env:...`) ([CONTRIBUTING](../../../CONTRIBUTING.md#determinism));
  `crates/m5emu/tests/snapshot.rs` at three points on the SenseCAP Watcher.
- E5 (manual, nightly): its CPU against Espressif's QEMU, 10^6 instructions (`-cpu esp32s3`,
  and its FPU and PIE case by case), see [xtensa-lx7](../../core/xtensa-lx7/README.md#qemu-oracle).
- E4: 309 proofs ran on it (294 with console checks, 266 with a golden picture). Blocks reached through a model (proofs): EFUSE 309, EXTMEM 309, GPIO 309, I2C_MST 309, INTERRUPT 309, IO_MUX 309, RTC 309, SHA 309, SPI0 309, SPI1 309, SYSTEM 309, SYSTIMER 309, TIMG0 309, UART0 309, UART1 309, USB_SERIAL_JTAG 309, WDEV 309, TIMG1 306, GDMA 290, FE 223, WIFI_MAC 223, WIFI_MAC2 220, I2S0 214, I2C0 194, LEDC 161, SPI3 125, SPI2 123, I2C1 112, I2S1 91, RMT 80, LCD_CAM 78, SDMMC 43, 0x60031000 24, USB_WRAP 18, USB_OTG 17, AES 10, 0x60042000 1, RSA 1, UART2 1. Blocks without a model (register RAM): APB_CTRL 309, APB_SARADC 309, ASSIST_DEBUG 309, BB 309, FE 309, FE2 309, NRX 309, SENSITIVE 309, BT 223, UHCI0 11. Recorded by `scripts/regress.py --coverage` ([coverage](../../../docs/coverage.json)).
- E3: 207 unit and integration tests: the bus (`src/bus/tests.rs`), GDMA (`dma_tests.rs`,
  registers cited), cache, machine, pins, timers; the register truth test (`tests/regtruth.rs`):
  2436 registers its models handle against the esp-pacs SVD with ESP-IDF's access types
  (`src/regspec.txt`), the differences that stay in `tests/regtruth.known`; the RTC and
  timer-group watchdogs bite.
- E3 (robustness): `tests/register_fuzz.rs`, random register traffic into the peripherals.
- E1: 10 guesses in the code; the entries under Known discrepancies.
- Gaps: caches are timing only (R17).

## Datasheets

- [Datasheet](https://www.espressif.com/sites/default/files/documentation/esp32-s3_datasheet_en.pdf)
- [Technical reference manual (register map)](https://www.espressif.com/sites/default/files/documentation/esp32-s3_technical_reference_manual_en.pdf)
- [Product page](https://www.espressif.com/en/products/socs/esp32-s3)

## Reference drivers

- [esp-idf: components/soc/esp32s3](https://github.com/espressif/esp-idf/tree/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32s3) (register headers, soc_caps.h)
- [esp-rs/esp-hal: esp-metadata/devices](https://github.com/esp-rs/esp-hal/tree/c2a815462da3d8a1091ca64a7fc6fca7c4aad1a8/esp-metadata/devices) (per-chip peripheral metadata)
- [espressif/qemu: hw/xtensa/esp32s3.c](https://github.com/espressif/qemu/blob/093b0c343e5457f16ead57d89cf2a75361cf3acf/hw/xtensa/esp32s3.c) (a working machine model)
