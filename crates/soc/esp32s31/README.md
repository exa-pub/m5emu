# ESP32-S31

Espressif SoC.

## For the model

- Newest Espressif SoC in the research; documents may be preliminary.
- Dual-core RISC-V, 240 or 320 MHz ([toolchain](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/tools/cmake/toolchain-esp32s31.cmake#L1), [Kconfig.cpu](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/esp_system/port/soc/esp32s31/Kconfig.cpu#L11-L14), [soc_caps.h](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32s31/include/soc/soc_caps.h#L182-L190)).
- Wi-Fi 6, BLE, 802.15.4, SDMMC host ([soc_caps.h](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32s31/include/soc/soc_caps.h#L94-L143), [Wi-Fi 6](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32s31/include/soc/soc_caps.h#L662-L672)).
- m5emu: not modelled yet; what it is and what a model needs is below.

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

## Datasheets

- [Product page](https://www.espressif.com/en/products/socs/esp32-s31)
- [Datasheet](https://www.espressif.com/sites/default/files/documentation/esp32-s31_datasheet_en.pdf)

## Reference drivers

- [esp-idf: components/soc/esp32s31](https://github.com/espressif/esp-idf/tree/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32s31) (register headers, soc_caps.h)
- [esp-rs/esp-hal: esp-metadata/devices](https://github.com/esp-rs/esp-hal/tree/c2a815462da3d8a1091ca64a7fc6fca7c4aad1a8/esp-metadata/devices) (per-chip peripheral metadata)

## Devices using it (4 families, 4 variants)

[espressif/esp32_s31_function_coreboard_1](../../../devices/espressif/src/esp32_s31_function_coreboard_1), [espressif/esp32_s31_korvo_1](../../../devices/espressif/src/esp32_s31_korvo_1), [espressif/esp_mosaico](../../../devices/espressif/src/esp_mosaico), [maza_ai/esp32_s31](../../../devices/maza_ai/src/esp32_s31)
