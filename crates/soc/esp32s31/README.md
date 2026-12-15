# ESP32-S31

Espressif SoC.

## For the model

- Newest Espressif SoC in the research; documents may be preliminary.
- Dual-core RISC-V, 240 or 320 MHz ([toolchain](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/tools/cmake/toolchain-esp32s31.cmake#L1), [Kconfig.cpu](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/esp_system/port/soc/esp32s31/Kconfig.cpu#L11-L14), [soc_caps.h](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32s31/include/soc/soc_caps.h#L182-L190)).
- Wi-Fi 6, BLE, 802.15.4, SDMMC host ([soc_caps.h](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32s31/include/soc/soc_caps.h#L94-L143), [Wi-Fi 6](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32s31/include/soc/soc_caps.h#L662-L672)).
- m5emu models it in this crate ([src](src)) as the P4's design at the S31's addresses; the device [espressif/esp32_s31_function_coreboard_1](../../../devices/espressif/src/esp32_s31_function_coreboard_1) uses it. State below.

## What it is (for the model)

Everything needed to build it is published: the register headers in esp-idf
([components/soc/esp32s31](https://github.com/espressif/esp-idf/tree/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32s31)),
the mask ROM `esp32s31_rev0_rom.elf` in [esp-rom-elfs 20260528](https://github.com/espressif/esp-rom-elfs/releases/tag/20260528)
(ROM revision 0; boards' xiaozhi v2.6.0 images accept chip revisions v0.0..v0.99), and the PIE
opcode table `xespv3p0` in Espressif's binutils (the toolchain's `objdump-xespv3p0` decodes the
firmware completely). Missing: a technical reference manual (only the datasheet is linked).

- **CPU**: two HP cores like the P4's: RV32IMAFC (`Tag_RISCV_arch` of the ROM:
  `rv32i2p1_m2p0_a2p1_f2p2_c2p0_zicsr2p0_zifencei2p0`), Zc* (`SOC_CPU_HAS_ZC_EXTENSIONS`; the
  xiaozhi image of the Function CoreBoard uses `cm.push`/`cm.pop` about 10 000 times), Zba/Zbb/Zbs
  (in the same image), FPU, hardware loops and PIE v3 (`SOC_CPU_HAS_FPU`, `_HWLOOP`, `_PIE`,
  `soc_caps.h`), CLIC with NLBITS 3 at 0x1080_0000 (`soc/clic_reg.h`; the P4's is at 0x2080_0000),
  wait-for-event (`SOC_CPU_SUPPORT_WFE`). An LP core runs ULP programs.
- **Memory** (`include/soc/soc.h`, `ext_mem_defs.h`): mask ROM 0x2F80_0000..0x2F85_0000 (320 KB),
  HP SRAM 0x2F00_0000..0x2F08_0000 (512 KB), LP RAM 0x2E00_0000 (32 KB), flash through the cache
  at 0x4000_0000 and PSRAM at 0x5000_0000, each behind a 1024-entry MMU with 64 KB pages (flash
  valid bit 12, PSRAM valid bit 11 — the P4's layout). HP peripherals 0x2010_0000.., LP
  peripherals 0x2070_0000..0x2082_0000, the cache controller at 0x2C00_0000.
- **Peripherals** (`register/soc/reg_base.h`): the P4's system blocks (HP_SYS 0x2058_6000,
  HP_SYS_CLKRST, LP_SYS 0x2070_0000, LP_AONCLKRST, separate flash and PSRAM MSPI at 0x2050_0000 and
  0x2050_2000, an interrupt matrix per core at 0x2058_5000/+0x800), with the S3's camera/LCD
  (LCD_CAM), USB OTG HS, USB-Serial/JTAG at 0x2039_1000, UART0 at 0x2038_A000, systimer at
  0x2039_9000, eFuse at 0x2071_5000, and a WiFi 6 / BLE / 802.15.4 radio.

A model is the P4's (CPU extensions in `riscv-rv32`, the CLIC, the MMUs and MSPI split) placed at
these addresses, with the S31's own interrupt numbers and eFuse layout. It follows the P4.

## State

xiaozhi v2.6.0 for the ESP32-S31-Function-CoreBoard-1 (ESP-IDF v6.1): the ROM prints
`ESP-ROM:esp32s31-20251218` and boots from SPI flash, loads the bootloader, which sets up the
clocks and loads the app; the app finds the 16 MB octal PSRAM, starts both cores at 320 MHz,
talks to the ES8311 on I2C, loads its speech models from flash, initialises Wi-Fi and goes into
Wi-Fi configuration mode (no saved network); it stops in the PHY's calibration, which waits on
the modem (0x2010_0000..: an analog-I2C register and a counter at 0x2010_D800), not modelled.

Modelled, with what differs from the P4: the memory map above; both cores (RV32IMAFC, Zc*, Zb*,
the newer CLIC, `EXT_ILL` for the lazy FPU) with core 1 held until the app releases it through
`HP_SYS_CLKRST_HPCORE1_CTRL0` (clock enable bit 1, reset bit 2); the interrupt matrix with its
169 sources (status at 0x2A8); HP_SYSTEM's software interrupts; HP_SYS_CLKRST's update strobes
and PLL calibrations (`ANA_PLL_CTRL0` 0x174); LP_SYS/LP_AONCLKRST/RTC timer (reset causes at
0x30/0x34, the 40 MHz crystal in `HP_CLK_CTRL` 0x48, `MAIN_TIMER_UPDATE` bit 27); the cache
controller (the P4's with its L1 registers 4 bytes on); the GPIO matrix's new layout over the
shared model (first 49 pins; the strapping word at 0x00); eFuse with its MAC in RD_MAC_SYS0/1 and
BLOCK0 in eight words; the flash and PSRAM MSPI and their MMUs; UART0/1, USB-Serial/JTAG,
systimer, timer groups, I2C0/1 (pads found in the matrix, so the board's chips answer), GP-SPI2,
SHA/AES/RSA, the RNG, I2S0/1 registers; the trace and bus-monitor blocks as RAM.

The ROM decodes the strapping word unlike `boot_mode.h` says: it boots from flash when bit 4 is
set and treats 0x08 as download mode (`ets_main`, 0x2F80_4728), so the model straps 0x10.

Missing, in the order the firmware needs it: the modem and PHY (Wi-Fi), PIE v3 (`xespv3p0`:
its instructions trap), the software TLB the JIT needs (the S31 runs on the interpreter), the AHB DMA (its layout differs from the P4's: five channels at 0x100
stride) and with it I2S audio, the I2S clocks in HP_SYS_CLKRST, timing (counted at 320 MHz).

## Datasheets

- [Product page](https://www.espressif.com/en/products/socs/esp32-s31)
- [Datasheet](https://www.espressif.com/sites/default/files/documentation/esp32-s31_datasheet_en.pdf)

## Reference drivers

- [esp-idf: components/soc/esp32s31](https://github.com/espressif/esp-idf/tree/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32s31) (register headers, soc_caps.h)
- [esp-rs/esp-hal: esp-metadata/devices](https://github.com/esp-rs/esp-hal/tree/c2a815462da3d8a1091ca64a7fc6fca7c4aad1a8/esp-metadata/devices) (per-chip peripheral metadata)

## Devices using it (4 families, 4 variants)

[espressif/esp32_s31_function_coreboard_1](../../../devices/espressif/src/esp32_s31_function_coreboard_1), [espressif/esp32_s31_korvo_1](../../../devices/espressif/src/esp32_s31_korvo_1), [espressif/esp_mosaico](../../../devices/espressif/src/esp_mosaico), [maza_ai/esp32_s31](../../../devices/maza_ai/src/esp32_s31)
