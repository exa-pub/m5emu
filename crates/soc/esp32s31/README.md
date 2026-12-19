# ESP32-S31

Espressif SoC.

## For the model

- Newest Espressif SoC in the research; documents may be preliminary.
- Dual-core RISC-V, 240 or 320 MHz ([toolchain](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/tools/cmake/toolchain-esp32s31.cmake#L1), [Kconfig.cpu](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/esp_system/port/soc/esp32s31/Kconfig.cpu#L11-L14), [soc_caps.h](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32s31/include/soc/soc_caps.h#L182-L190)).
- Wi-Fi 6, BLE, 802.15.4, SDMMC host ([soc_caps.h](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32s31/include/soc/soc_caps.h#L94-L143), [Wi-Fi 6](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32s31/include/soc/soc_caps.h#L662-L672)).
- m5emu models it in this crate ([src](src)) as the P4's design at the S31's addresses, with the C5/C6 modem; the device [espressif/esp32_s31_function_coreboard_1](../../../devices/espressif/src/esp32_s31_function_coreboard_1) uses it. State below.

## What it is (for the model)

Everything needed to build it is published: the register headers in esp-idf
([components/soc/esp32s31](https://github.com/espressif/esp-idf/tree/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32s31)),
the mask ROM `esp32s31_rev0_rom.elf` in [esp-rom-elfs 20260528](https://github.com/espressif/esp-rom-elfs/releases/tag/20260528)
(ROM revision 0; boards' xiaozhi v2.6.0 images accept chip revisions v0.0..v0.99), and the PIE
`xespv3p0` instructions in Espressif's LLVM ([espressif/llvm-project 132eafa3](https://github.com/espressif/llvm-project/tree/132eafa3c5f28c4e78df0a51b820c2577c937e0a); the toolchain's
`objdump-xespv3p0` decodes the firmware completely). Missing: a technical reference manual (only the datasheet is linked).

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
talks to the ES8311 on I2C and plays its start sound on I2S, loads its speech models from flash,
calibrates the PHY, starts Wi-Fi in station + soft-AP mode (`Xiaozhi-xxxx`) and enters Wi-Fi
configuration mode, as a board without saved credentials does: the soft AP's beacons
(`Xiaozhi-xxxx`) go on the air, its scans send probe requests and receive the world's answers.
ESP-IDF v6.1's own `wifi/getting_started/station` example (built by `scripts/idf-example/build.sh`)
joins the world's access point (WPA2) and gets its address by DHCP.

Modelled, with what differs from the P4: the memory map above, behind a software TLB and
code-page versions (`emu_core::pagemap`), so the RISC-V JIT runs on the S31 (the lockstep test
finds JIT and interpreter identical on the xiaozhi image), and with lazy device time
(`esp_soc::devtime`); both cores (RV32IMAFC, Zc*, Zb*, the newer CLIC, `EXT_ILL` for the lazy
FPU and PIE) with core 1 held until the app releases it through `HP_SYS_CLKRST_HPCORE1_CTRL0`
(clock enable bit 1, reset bit 2); PIE v3 (`xespv3p0`): the `Esp32V3P0Inst` instructions of Espressif's LLVM (generated by
`scripts/piegen.py`), whose instructions carry the same operands per name as v2p2, so the P4's
semantics apply (v3-only names stop the machine with their name, as on the P4); the interrupt
matrix with its 169 sources (status at 0x2A8); HP_SYSTEM's software interrupts; HP_SYS_CLKRST's
update strobes and PLL calibrations (`ANA_PLL_CTRL0` 0x174) and the I2S clocks (0xE8..0x108,
mirrored into the I2S model); LP_SYS/LP_AONCLKRST/RTC timer (reset causes at 0x30/0x34, the 40
MHz crystal in `HP_CLK_CTRL` 0x48, `MAIN_TIMER_UPDATE` bit 27); the cache controller (the P4's
with its L1 registers 4 bytes on); the GPIO matrix's new layout over the shared model (first
49 pins; the strapping word at 0x00); eFuse with its MAC in RD_MAC_SYS0/1 and BLOCK0 in eight
words; the flash and PSRAM MSPI and their MMUs; UART0/1, USB-Serial/JTAG, systimer, timer
groups, I2C0/1 (pads found in the matrix, so the board's chips answer), GP-SPI2, SHA/AES/RSA,
the RNG; the AHB DMA (`S31AhbDma`: the C5's model behind the S31's layout — interrupt registers
of RX/TX channel n at 0x10n / 0x50 + 0x10n, channel registers from 0x100/0x180 + 0x100n with
the descriptor address at +0x14 — and its I2S peripheral ids 1..4 and 5..8) and I2S0/1 through
it (`i2s.rs`, the P4's pump; data on matrix signals 28 and 34, found through the S31's own
out/in-select registers, so the codec on GPIO 54/56 hears it); the modem: the front end's
calibration handshakes (the C5's `modem.rs`, the same IP), a microsecond counter at
MODEM_PWR + 0x800 that `phy_wait_i2c_sdm_stable` times out on, the analog I2C master at
0x2010_F800 (the C6's) with the RF PLL's calibration-done flags (block 0x62, registers 1 and 14,
bit 7) that `phy_wait_rfpll_cal_end` and `phy_rfpll_chgp_cal` poll, and the 802.11 MAC at
0x2010_4000 (the C6's model and the C5's transmit/receive glue, `wifi.rs`, on the world's air).
Its register map was compared function by function with the C5's, whose MAC the model serves
unchanged (ESP-IDF v6.1 `libpp.a` of both chips, `periph.rs` `S31WifiMac::map`): the same up to
+0xC98, one word further from +0xCA0 to +0xEB8 (`hal_init` +0xDE0, transmit queue n at +0xD70 -
16n, the transmit-state words of `hal_mac_get_txq_state`/`hal_mac_clr_txq_state` at +0xCB4/+0xCBC
and +0xCB0/+0xCB8), and the transmit result of queue n at +0x153C - 124n where the C5 has
+0x1514 - 120n (`hal_mac_get_txq_pmd`); that the shift begins at the unused word +0xC9C is a
guess. Software writes the high bits of its DMA addresses (0x2F0) into +0xC70 itself
(`mac_rxbuf_init`). The trace and bus-monitor blocks read back as written.

GP-SPI2 and GP-SPI3 reach the board's SPI bus with the pads the GPIO matrix gives their signals
(SPI2 CLK 53, D 55, CS0 62; SPI3 CLK 47, D 49, CS0 52), their data through the AXI DMA at
0x2034_8000 (the P4's layout, `esp32c5::periph::AxiDma`; SPI2 is peripheral 1, SPI3 2,
`hal/gdma_channel.h`). The board's chips run in emulated time as on the C6 (an e-paper's BUSY
follows its refresh). A pad the matrix gives a GP-SPI chip select (SPI2 CS0-5 62-67, SPI3 CS0-2
52, 46, 45) carries the controller's select, high between transactions, not GPIO_OUT: a QSPI
panel ends each command when its select rises (the ESP-Mosaico's CO5300).

LCD_CAM's LCD in RGB mode (`periph::S31LcdCam`, `lcd.rs`): the S3's LCD with the S31's register
layout (ESP-IDF v6.1 `hal/lcd_ll.h`: RGB_MODE_EN in LCD_MISC bit 3, 16-bit active/total heights
and widths in LCD_RGB_VERTICAL/HORIZONTAL, bytes per pixel in LCD_BYTE_MODE), the pixel clock from
HP_SYS_CLKRST's `LCDCAM_LCD_CTRL0` (0x150) over LCD_CLKCNT_N + 1. The panel takes the frame from
the AXI DMA out-channel bound to LCD0 (peripheral 0) at its pixel clock, a FIFO of 64 bytes ahead,
completing each descriptor it empties (OUT_EOF, which ESP-IDF's bounce-buffer mode refills on),
and each frame raises VSYNC_END (source 13). It takes 512 bytes at a time at the deadline
`S31LcdCam::cycles_until_chunk` names, which also bounds the idle skip, so lazy device time is
exact (the lockstep test with `M5EMU_LOCKSTEP_EAGER=1` is identical on the Korvo and Mosaico).
The APLL as the LCD clock's source is taken at 160 MHz (its frequency is not modelled here).

The RMT (0x2035_5000) has the S3's register map and is the S3's model; what a channel sends reaches
the pad its signal (`RMT_SIG_OUT0_IDX` 246 + n) is routed to: xiaozhi's main loop waits for its
WS2812's refresh before it shows its first alert. The SAR ADC (0x2081_5000) finishes a one-shot
conversion at once (SAR1/SAR2_DONE in INT_RAW bits 31/30) and reads 0, the top of the S31's
inverted range (no pad voltage is modelled, a guess). The eFuse user-data block (`BLOCK_USR_DATA`,
0x88) holds what the board's `efuse_user_data` says (the ESP-Mosaico's hardware revision).

The ROM decodes the strapping word unlike `boot_mode.h` says: it boots from flash when bit 4 is
set and treats 0x08 as download mode (`ets_main`, 0x2F80_4728), so the model straps 0x10.

All 62 GPIO pads (pin, input- and output-selection registers of pins 49-61 included; the shared
model's S3 offsets cover the first 49). The flash and PSRAM MMUs' page sizes follow
`SPI_MMU_PAGE_SIZE` in their `MMU_POWER_CTRL` registers (`mmu_ll_set_page_size`: flash 256, 128,
64 or 32 KB for codes 0-3, PSRAM 64, 32, 16 or 8 KB): ESP-IDF's station example built for its
default 2 MB flash runs on 32 KB pages (proof `station-32k-pages`). The flash MMU leaves reset at
64 KB pages (code 2), what the ROM and the direct app entry map with; the register header's reset
value 0 (256 KB) is not what boots (a guess).

Missing, in the order the firmware needs it: BLE and 802.15.4, the camera (LCD_CAM's CAM side,
the Korvo's DVP sensor), LCD_CAM's i80 mode, ADC pad voltages, timing (counted at 320 MHz). The radio's channel is not reported to the air: the world
takes it from the channel the station's probe requests name, as on the C5 and C6.

## Known discrepancies

- Counted at 320 MHz; its ADC reads 0 (no pad voltage), the APLL as the LCD clock is taken at 160
  MHz; its Wi-Fi MAC is the C5's with the register offsets of the S31's library, where one shift
  (from +0xCA0) is a guess, and inserts the HT Control field of a +HTC frame as the C5's does (not
  checked on the S31); BLE and 802.15.4 are not modelled.

## Correctness

Evidence by [level](../../../CONTRIBUTING.md#evidence-levels), after the audit (December 2026); risks in [risks.md](../../../docs/audit/risks.md):

- E5 (manual): lockstep with eager device time on the Korvo and Mosaico images.
- E5 (manual): every proof of this SoC repeated byte for byte, again, as a branch and from a snapshot saved at a random time and loaded in a new process (`regress.py --twice same+branch+snapshot`, WP3); the exact knobs on its share of 24 proofs on all seven SoCs (`--twice env:...`) ([CONTRIBUTING](../../../CONTRIBUTING.md#determinism)); `crates/m5emu/tests/snapshot.rs` at three points on the Function CoreBoard.
- E4: 7 proofs ran on it (7 with console checks, 3 with a golden picture). Blocks reached through a model (proofs): 0x20100000 7, 0x20104000 7, 0x2010d000 7, 0x2010f000 7, EFUSE 7, FLASH_SPI0 7, FLASH_SPI1 7, GPIO 7, HP_SYS 7, HP_SYS_CLKRST 7, INTMTX 7, IO_MUX 7, LP_AONCLKRST 7, LP_SYS 7, RTC_TIMER 7, SHA 7, SYSTIMER 7, TIMG0 7, TIMG1 7, TRNG 7, UART0 7, USB_SERIAL_JTAG 7, AHB_DMA 4, I2S0 4, PSRAM_MSPI0 4, PSRAM_MSPI1 4, AES 3, AXI_DMA 3, I2C0 3, RMT 3, I2C1 2, ADC 1, LCD_CAM 1, SPI2 1, SPI3 1. Blocks without a model (register RAM): 0x20105000 7, 0x20107000 7, 0x20108000 7, 0x20109000 7, 0x2010f000 7, CNNT_SYS 7, HP_ALIVE_SYS 7, HP_PERI0_PMS 7, HP_PERI1_PMS 7, KEYMNG 7, LP_ANA 7, LP_GPIO 7, LP_PERICLKRST 7, LP_PERI_PMS/LP_TEE/LP_APM 7, PMU 7, RTC_WDT 7, TEE/APM 7, TSENS 7, IOMUX_MSPI_PIN 4, 0x20106000 3. Recorded by `scripts/regress.py --coverage` ([coverage](../../../docs/coverage.json)).
- E3: 5 tests.
- E1: 7 guesses in the code; WiFi register offsets partly guessed (README's known discrepancies).
- E3 (WP1): the register truth test (`tests/regtruth.rs`): 2389 registers its models handle against the esp-pacs SVD with ESP-IDF's access types (`src/regspec.txt`), the differences that stay listed with their reasons in `tests/regtruth.known` ([summary](../../../docs/audit/regtruth.md)); the RTC and timer-group watchdogs bite.
- E3 (robustness): `tests/register_fuzz.rs`, random register traffic into the peripherals.
- Gaps: TSENS and PMS blocks answer from their descriptions only ([R8](../../../docs/audit/risks.md#r8)); evidence is thin.

## Datasheets

- [Product page](https://www.espressif.com/en/products/socs/esp32-s31)
- [Datasheet](https://www.espressif.com/sites/default/files/documentation/esp32-s31_datasheet_en.pdf)

## Reference drivers

- [esp-idf: components/soc/esp32s31](https://github.com/espressif/esp-idf/tree/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32s31) (register headers, soc_caps.h)
- [esp-rs/esp-hal: esp-metadata/devices](https://github.com/esp-rs/esp-hal/tree/c2a815462da3d8a1091ca64a7fc6fca7c4aad1a8/esp-metadata/devices) (per-chip peripheral metadata)

## Devices using it (4 families, 4 variants)

[espressif/esp32_s31_function_coreboard_1](../../../devices/espressif/src/esp32_s31_function_coreboard_1), [espressif/esp32_s31_korvo_1](../../../devices/espressif/src/esp32_s31_korvo_1), [espressif/esp_mosaico](../../../devices/espressif/src/esp_mosaico), [maza_ai/esp32_s31](../../../devices/maza_ai/src/esp32_s31)
