# ESP32-P4

Espressif's dual-core RISC-V application processor without a radio: MIPI-DSI and MIPI-CSI, a
2D-DMA and a pixel accelerator, and Wi-Fi from a C6 or C5 co-processor. This crate ([src](src))
models silicon before v3 and v3; the CPU is [riscv-rv32](../../core/riscv-rv32). The devices are
in the [catalog](../../../docs/catalog.md).

## For the model

- Wi-Fi comes from an ESP32-C6/C5 co-processor through ESP-Hosted ([esp-hosted-mcu README](https://github.com/espressif/esp-hosted-mcu/blob/d064eadda3c4d9395d65ecc952affd87d395f68c/README.md#L124-L131)).
- Dual-core RISC-V with FPU, 400 MHz (360 MHz on silicon before v3) ([toolchain](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/tools/cmake/toolchain-esp32p4.cmake#L1), [Kconfig.cpu](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/esp_system/port/soc/esp32p4/Kconfig.cpu#L1-L16), [soc_caps.h](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32p4/include/soc/soc_caps.h#L183-L191)).
- No radio (soc_caps.h has no SOC_WIFI_SUPPORTED / SOC_BT_SUPPORTED); MIPI-DSI, SDMMC host ([soc_caps.h](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32p4/include/soc/soc_caps.h#L44-L105)).
- Sources: esp-idf [2ef4b3a9](https://github.com/espressif/esp-idf/tree/2ef4b3a9efb42740056f535aa2ff3312f8434c38)
  (`components/soc/esp32p4/register/hw_ver1` for silicon before v3, `hw_ver3` for v3), the mask
  ROMs `esp32p4_rev0_rom.elf` (v0.x/v1.x) and `esp32p4_rev300_rom.elf` (v3) of
  [esp-rom-elfs 20260528](https://github.com/espressif/esp-rom-elfs/releases/tag/20260528), and the PIE
  instruction descriptions of Espressif's LLVM
  ([espressif/llvm-project 132eafa3](https://github.com/espressif/llvm-project/tree/132eafa3c5f28c4e78df0a51b820c2577c937e0a),
  `llvm/lib/Target/RISCV/RISCVInstrInfoESPV.td`, `RISCVESPOperands.td`).
- Two firmware builds: `p4` images (`min_chip_rev_full` 100..199, ROM rev0, PIE `xespv2p1`) and
  `p4x` images (301..399, ROM rev300, PIE `xespv2p2` plus Zba/Zbb/Zbs). The chip revision in the
  eFuses decides which ROM a device boots; a device names its revision.

## Design

The CPU and the interrupts are described in [lib.rs](src/lib.rs), the memory map in
[bus.rs](src/bus.rs), the peripherals in [periph.rs](src/periph.rs). The Wi-Fi co-processor is
a second machine (`esp_soc::coproc`) whose SDIO slave the P4's SD/MMC host talks to. Pictures
take these paths:

```mermaid
flowchart LR
  cam[board camera] --> csi[CSI bridge and ISP<br>csi.rs]
  csi --> gdma1[DW_GDMA] --> fb[(frame buffer)]
  draw[drawn areas] --> dma2d[2D-DMA<br>dma2d.rs] --> fb
  dma2d <--> ppa[PPA<br>ppa.rs]
  fb --> gdma2[DW_GDMA] --> dsi[DSI bridge and host<br>dsi.rs] --> panel[board panel]
```

## Known discrepancies

- Core 1 runs the ROM from reset and waits for its boot address, where silicon holds it until
  HP_SYS_CLKRST releases it (the same software-visible effect, more host time).
- The strapping register reads 0x08 (SPI boot) and the eFuse `PSRAM_CAP` codes are guesses.
- The cache controller completes everything at once and keeps no contents.
- LEDC: a gamma fade loads its start duty at the first timer overflow after DUTY_START and steps
  from there; when the hardware loads it is not documented.
- MCPWM: the C6's model, which leaves out carriers, dead time, faults and capture; its registers
  past 0x124 read back as written.
- The LP ADC turns a voltage into a code by the C6's calibration curve, as none for the P4 is at
  hand; the SAR ADC's conversions are not modelled.
- The ISP takes a new gamma curve or camera configuration (`GAMMA_UPDATE`, `CAM_UPDATE_REG`) at
  once, where silicon's moment is undocumented; a camera frame comes every 1/30 s (a guess).
- The DSI link is not simulated beyond the packets panels are initialised with; the D-PHY and
  the CSI-2 host are configured open loop and not modelled beyond their registers.
- The board's parts catch up with device time when one is due, at least every 100 µs and at
  every read of GPIO_IN, so what an expander drives after an I2C write follows within 100 µs.
- v3 runs on the registers of silicon before v3: the differences of `hw_ver3` are not modelled
  (the 2D-DMA's channel counts aside), and v3 is counted at 360 MHz, not 400.
- PIE: the FFT, complex-multiply, compare and the remaining instruction families stop the
  machine with their name.
- Not modelled: the ETM, PARLIO, the LP core, H.264, JPEG, the Ethernet MAC, the DW-GDMA's memory
  copies, the ADC's DMA mode. The PPA and 2D-DMA take no time. USB OTG HS is the shared DWC2 model
  (device mode and register read-back).

## Correctness

Evidence by [level](../../../CONTRIBUTING.md#evidence-levels); risks in
[docs/risks.md](../../../docs/risks.md):

- E5 (manual): lockstep with eager device time on the chatbot and P4X xiaozhi images and both
  co-processor pairs.
- E5 (manual): every proof of this SoC repeats byte for byte, as a branch and from a snapshot
  loaded in a new process (`regress.py --twice same+branch+snapshot`), and with the determinism
  knobs (`--twice env:...`) ([CONTRIBUTING](../../../CONTRIBUTING.md#determinism));
  `crates/m5emu/tests/snapshot.rs` at three points on the P4X Function EV and the
  P4-WIFI6-Touch-LCD-4B with its C6.
- E5 (manual, nightly): its CPU against Espressif's QEMU, 10^6 instructions (`-M esp32p4`,
  and Zcmp, Zcmt and Zcb on `-M virt`; not the PIE and the hardware loops), see
  [the QEMU oracle](../../core/xtensa-lx7/README.md#qemu-oracle).
- E4: 46 proofs ran on it (45 with console checks, 43 with a golden picture). Blocks reached through a model (proofs): ADC 46, CRYPTO 46, DSI 46, EFUSE 46, FLASH_SPI0 46, FLASH_SPI1 46, GPIO 46, HP_SYS 46, HP_SYS_CLKRST 46, INTMTX 46, IO_MUX 46, LP_ADC 46, LP_CLKRST 46, LP_GPIO 46, LP_I2C_ANA_MST 46, LP_SYS 46, LP_TIMER 46, LP_WDT 46, PSRAM_MSPI0 46, PSRAM_MSPI1 46, SDMMC 46, SYSTIMER 46, TIMG0 46, TIMG1 46, UART0 46, USB_SERIAL_JTAG 46, DMAC 44, LP_IOMUX 44, LEDC 41, USB2 41, AHB_DMA 39, I2C1 39, DMA2D 38, UART1 26, I2S0 23, I2S1 16, PMU 13, I2C0 11, AXI_DMA 8, PPA 6, REGDMA 5, SPI2 4, LP_I2C 2, RMT 2, CSI 1, ISP 1, LP_TSENSOR 1. Blocks without a model (register RAM): KEYMNG 46, LP_ANALOG_PERI 46, LP_PERI 46, LP_UART 46, PMU 33, USB_WRAP 32, UART2 29, UART3 29, UART4 29, 0x50126000 19, REGDMA 11, EMAC 5, AXI_ICM 4, USB11 2, JPEG 1, USBPHY 1. Recorded by `scripts/regress.py --coverage` ([coverage](../../../docs/coverage.json)).
- E3: 21 tests, few per model: DSI 2, CSI 2, 2D-DMA 3, PPA 4 (its output is bounded), the
  peripherals 7; `tests/coherence.rs`; `tests/register_fuzz.rs`, random register traffic into
  the peripherals. The register truth test (`tests/regtruth.rs`): 3548 registers its models
  handle against the esp-pacs SVD with ESP-IDF's access types (`src/regspec.txt`), the
  differences that stay in `tests/regtruth.known`; the RTC and timer-group watchdogs bite.
- E1: 10 guesses in the code; the entries under Known discrepancies.
- Gaps: shared CLIC and DMA from the C5 crate (R16); LP registers answer from their descriptions only (R8); caches are not storage, so missing cache write-backs around DMA go
  unnoticed (`tests/coherence.rs`, R17).

## Datasheets

- [Datasheet](https://www.espressif.com/sites/default/files/documentation/esp32-p4_datasheet_en.pdf)
- [Technical reference manual (register map)](https://www.espressif.com/sites/default/files/documentation/esp32-p4_technical_reference_manual_en.pdf)
- [Product page](https://www.espressif.com/en/products/socs/esp32-p4)

## Reference drivers

- [esp-idf: components/soc/esp32p4](https://github.com/espressif/esp-idf/tree/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32p4) (register headers, soc_caps.h)
- [esp-rs/esp-hal: esp-metadata/devices](https://github.com/esp-rs/esp-hal/tree/c2a815462da3d8a1091ca64a7fc6fca7c4aad1a8/esp-metadata/devices) (per-chip peripheral metadata)
- [espressif/qemu: hw/riscv/esp32p4.c](https://github.com/espressif/qemu/blob/093b0c343e5457f16ead57d89cf2a75361cf3acf/hw/riscv/esp32p4.c) (a working machine model)
- [espressif/esp-hosted-mcu](https://github.com/espressif/esp-hosted-mcu/blob/d064eadda3c4d9395d65ecc952affd87d395f68c/README.md)
