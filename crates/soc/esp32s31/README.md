# ESP32-S31

Espressif's newest dual-core RISC-V SoC, with Wi-Fi 6, BLE and 802.15.4. This crate ([src](src))
models it as the [P4](../esp32p4)'s design at the S31's addresses, with the C5/C6 modem; the CPU
is [riscv-rv32](../../core/riscv-rv32). The devices are in the
[catalog](../../../docs/catalog.md).

## For the model

- Dual-core RISC-V, 240 or 320 MHz ([toolchain](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/tools/cmake/toolchain-esp32s31.cmake#L1), [Kconfig.cpu](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/esp_system/port/soc/esp32s31/Kconfig.cpu#L11-L14), [soc_caps.h](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32s31/include/soc/soc_caps.h#L182-L190)).
- Wi-Fi 6, BLE, 802.15.4, SDMMC host ([soc_caps.h](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32s31/include/soc/soc_caps.h#L94-L143), [Wi-Fi 6](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32s31/include/soc/soc_caps.h#L662-L672)).
- Sources: the register headers in esp-idf
  ([components/soc/esp32s31](https://github.com/espressif/esp-idf/tree/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32s31)),
  the mask ROM `esp32s31_rev0_rom.elf` in
  [esp-rom-elfs 20260528](https://github.com/espressif/esp-rom-elfs/releases/tag/20260528) (ROM
  revision 0; boards' xiaozhi v2.6.0 images accept chip revisions v0.0..v0.99), and the PIE
  `xespv3p0` instructions in Espressif's LLVM
  ([espressif/llvm-project 132eafa3](https://github.com/espressif/llvm-project/tree/132eafa3c5f28c4e78df0a51b820c2577c937e0a)).
  There is no technical reference manual yet, only the datasheet; documents may be preliminary.

## Design

The S31 is the P4's CPU (the extensions in `riscv-rv32`), CLIC, MMUs and split flash and PSRAM
MSPI, placed at the S31's addresses with its own interrupt numbers and eFuse layout; where the
S31 moved registers inside a block, the model says so at the block. The CPU is described in
[lib.rs](src/lib.rs), the memory map in [bus.rs](src/bus.rs), the peripherals in
[periph.rs](src/periph.rs), the LCD in [lcd.rs](src/lcd.rs), Wi-Fi in [wifi.rs](src/wifi.rs).

## Known discrepancies

- Counted at 320 MHz, with no timing model.
- The SAR ADC reads 0, the top of the S31's inverted range: no pad voltage is modelled (a guess).
- The APLL as the LCD clock's source is taken at 160 MHz.
- The Wi-Fi MAC is the C5's with the register offsets of the S31's library, where one shift (from
  +0xCA0) is a guess, and inserts the HT Control field of a +HTC frame as the C5's does (not
  checked on the S31). The radio's channel is not reported to the air: the world takes it from
  the channel the station's probe requests name.
- The flash MMU leaves reset at 64 KB pages (code 2), what the ROM and the direct app entry map
  with; the register header's reset value 0 (256 KB) is not what boots (a guess).
- The two LEDCs are the P4's; their clock sources and signals are taken from ESP-IDF's driver
  for the S31 ([ledc_ll.h](https://github.com/espressif/esp-idf/blob/bd705822bf0032c862422c999a8ef7d89bdff617/components/esp_hal_ledc/esp32s31/include/hal/ledc_ll.h#L351-L375)),
  newer than the register headers.
- The SD/MMC host is the P4's; a card is reached only through the IO MUX pads of its slot
  ([sdmmc_pins.h](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/esp_hal_sd/esp32s31/include/soc/sdmmc_pins.h)).
- Not modelled: BLE and 802.15.4, the camera (LCD_CAM's CAM side), LCD_CAM's i80 mode, the
  four MCPWMs (their registers moved and their output signals are not contiguous).

## Correctness

Evidence by [level](../../../CONTRIBUTING.md#evidence-levels); risks in
[docs/risks.md](../../../docs/risks.md):

- E5 (manual): lockstep with eager device time on the Korvo and Mosaico images.
- E5 (manual): every proof of this SoC repeats byte for byte, as a branch and from a snapshot
  loaded in a new process (`regress.py --twice same+branch+snapshot`), and with the determinism
  knobs (`--twice env:...`) ([CONTRIBUTING](../../../CONTRIBUTING.md#determinism));
  `crates/m5emu/tests/snapshot.rs` at three points on the Function CoreBoard.
- E4: 7 proofs ran on it (7 with console checks, 3 with a golden picture). Blocks reached through a model (proofs): 0x20100000 7, 0x20104000 7, 0x2010d000 7, 0x2010f000 7, EFUSE 7, FLASH_SPI0 7, FLASH_SPI1 7, GPIO 7, HP_SYS 7, HP_SYS_CLKRST 7, INTMTX 7, IO_MUX 7, LP_AONCLKRST 7, LP_SYS 7, RTC_TIMER 7, SHA 7, SYSTIMER 7, TIMG0 7, TIMG1 7, TRNG 7, UART0 7, USB_SERIAL_JTAG 7, AHB_DMA 4, I2S0 4, PSRAM_MSPI0 4, PSRAM_MSPI1 4, AES 3, AXI_DMA 3, I2C0 3, RMT 3, I2C1 2, ADC 1, LCD_CAM 1, RTC_WDT 1, SPI2 1, SPI3 1, TSENS 1. Blocks without a model (register RAM): 0x20105000 7, 0x20107000 7, 0x20108000 7, 0x20109000 7, 0x2010f000 7, CNNT_SYS 7, HP_ALIVE_SYS 7, HP_PERI0_PMS 7, HP_PERI1_PMS 7, KEYMNG 7, LP_ANA 7, LP_GPIO 7, LP_PERICLKRST 7, LP_PERI_PMS/LP_TEE/LP_APM 7, PMU 7, TEE/APM 7, RTC_WDT 6, TSENS 6, IOMUX_MSPI_PIN 4, 0x20106000 3. Recorded by `scripts/regress.py --coverage` ([coverage](../../../docs/coverage.json)).
- E3: 5 tests. The register truth test (`tests/regtruth.rs`): 2389 registers its models handle
  against the esp-pacs SVD with ESP-IDF's access types (`src/regspec.txt`), the differences that
  stay in `tests/regtruth.known`; the RTC and timer-group watchdogs bite.
- E3 (robustness): `tests/register_fuzz.rs`, random register traffic into the peripherals.
- E1: 7 guesses in the code; the entries under Known discrepancies.
- Gaps: the PMS block answers from its description only (R8); evidence is thin.

## Datasheets

- [Product page](https://www.espressif.com/en/products/socs/esp32-s31)
- [Datasheet](https://www.espressif.com/sites/default/files/documentation/esp32-s31_datasheet_en.pdf)

## Reference drivers

- [esp-idf: components/soc/esp32s31](https://github.com/espressif/esp-idf/tree/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32s31) (register headers, soc_caps.h)
- [esp-rs/esp-hal: esp-metadata/devices](https://github.com/esp-rs/esp-hal/tree/c2a815462da3d8a1091ca64a7fc6fca7c4aad1a8/esp-metadata/devices) (per-chip peripheral metadata)
