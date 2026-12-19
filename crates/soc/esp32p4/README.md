# ESP32-P4

Espressif SoC.

## For the model

- Wi-Fi comes from an ESP32-C6/C5 co-processor through ESP-Hosted ([esp-hosted-mcu README](https://github.com/espressif/esp-hosted-mcu/blob/d064eadda3c4d9395d65ecc952affd87d395f68c/README.md#L124-L131)).
- Dual-core RISC-V with FPU, 400 MHz (360 MHz on silicon before v3) ([toolchain](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/tools/cmake/toolchain-esp32p4.cmake#L1), [Kconfig.cpu](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/esp_system/port/soc/esp32p4/Kconfig.cpu#L1-L16), [soc_caps.h](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32p4/include/soc/soc_caps.h#L183-L191)).
- No radio (soc_caps.h has no SOC_WIFI_SUPPORTED / SOC_BT_SUPPORTED); MIPI-DSI, SDMMC host ([soc_caps.h](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32p4/include/soc/soc_caps.h#L44-L105)).
- m5emu models silicon before v3 in this crate ([src](src)); the device
  [espressif/esp32_p4_function_ev_board](../../../devices/espressif/src/esp32_p4_function_ev_board)
  uses it. The design is below; what exists of it is under "State".

## Design

Pinned sources: esp-idf [2ef4b3a9](https://github.com/espressif/esp-idf/tree/2ef4b3a9efb42740056f535aa2ff3312f8434c38)
(`components/soc/esp32p4/register/hw_ver1` for silicon before v3, `hw_ver3` for v3), the mask ROMs
`esp32p4_rev0_rom.elf` (v0.x/v1.x) and `esp32p4_rev300_rom.elf` (v3) of
[esp-rom-elfs 20260528](https://github.com/espressif/esp-rom-elfs/releases/tag/20260528), and the
PIE instruction descriptions of Espressif's LLVM
([espressif/llvm-project 132eafa3](https://github.com/espressif/llvm-project/tree/132eafa3c5f28c4e78df0a51b820c2577c937e0a),
`llvm/lib/Target/RISCV/RISCVInstrInfoESPV.td`, `RISCVESPOperands.td`).

**Two firmware builds.** xiaozhi and the vendors ship `p4` images (`min_chip_rev_full` 100..199,
ROM rev0, PIE `xespv2p1`) and `p4x` images (301..399, ROM rev300, PIE `xespv2p2` plus Zba/Zbb/Zbs:
the v3 core has bit manipulation, found by disassembling the v2.6.0 function-EV-board images).
The chip revision in the eFuses decides which ROM a device boots; a device names its revision.

**CPU.** Two HP cores, RV32IMAFC (the ROMs' `Tag_RISCV_arch` is `rv32i2p0_m2p0_a2p0_f2p0_c2p0`)
with Zca/Zcb/Zcf/Zcmp/Zcmt (`SOC_CPU_HAS_ZC_EXTENSIONS`), the custom Xesppie SIMD unit and Xesploop
hardware loops (`SOC_CPU_HAS_PIE`, `SOC_CPU_HAS_HWLOOP`, `soc_caps.h` lines 183-214), at 360 MHz
(400 MHz on v3). FP state follows `mstatus.FS`; PIE and the loops have Espressif CSRs that enable
them (`CSR_PIE_STATE_REG` 0x7F2, `CSR_HWLP_STATE_REG` 0x7F1, loop registers 0x7C6..0x7CB,
`components/riscv/include/riscv/csr_pie.h`, `csr_hwlp.h`): FreeRTOS turns each off per task and
saves it lazily on the illegal-instruction trap, so the model must trap while a unit is off. In
`riscv-rv32`: F with fcsr, the Zc* forms, Zb*, the loop CSRs, and Xesppie decoded from the opcode
tables (operands checked against objdump); semantics of the SIMD instructions come one class at a
time, an unimplemented one stops the machine with its name. An LP core (RV32IMAC) runs only what
ULP programs load into LP RAM; it is not modelled.

**Interrupts.** A CLIC per HP core (`soc/clic_reg.h`, NLBITS 3, 0x2080_0000), behind an interrupt
matrix per core (`DR_REG_INTERRUPT_CORE0_BASE` 0x500D_6000, core 1 at +0x800) routing ~130 sources
(`soc/interrupts.h`) to CLIC lines 16..47. The C5's CLIC model (levels, thresholds, hardware
vectors) applies unchanged; the core side is `riscv_rv32::Cpu::clic`.

**Memory map** (`include/soc/soc.h`, `ext_mem_defs.h`): mask ROM 0x4FC0_0000 (128 KB); L2MEM
0x4FF0_0000..0x4FFC_0000 (768 KB, the ROM keeps its stack and data at the top);
TCM 0x3010_0000 (8 KB); LP ROM 0x5010_0000, LP RAM 0x5010_8000 (32 KB); flash through the cache
at 0x4000_0000 and PSRAM at 0x4800_0000, each 64 MB through its own 1024-entry MMU (entry bits:
flash valid 12, PSRAM valid 11, page in the low bits); HP peripherals 0x5000_0000..0x5010_0000,
LP peripherals 0x5011_0000..0x5013_0000; the CPU's own blocks (cache controller, trace, bus
monitor) at 0x3FF0_0000.

**Peripherals, in the order firmware needs them.** Boot: LP_AON/LP_CLKRST/LP_WDT (reset cause,
software reset, RTC timer), HP_SYS and HP_SYS_CLKRST (clock gates, core 1 reset/stall), eFuse
(chip revision), the flash MSPI (`FLASH_SPI0/1`, 0x5008_C000) and the cache controller, the
PSRAM MSPI (`PSRAM_MSPI0/1`, 0x5008_E000), UART0, USB-Serial/JTAG (0x500D_2000), systimer
(0x500E_2000), timer groups. Then the board's buses: GPIO matrix and IO_MUX, I2C0/1, GP-SPI2/3,
the AHB and AXI GDMA (the AXI one with separate link-address registers like the C5's AHB DMA),
I2S0..2, LEDC, the RMT's transmitters (0x500A_2000, the S3's register map: an LED strip's
frames reach the board, and a driver that waits for TX_END goes on). Displays: MIPI-DSI host and bridge (0x500A_0000) fed by the DPI from the 2D-DMA and
PSRAM frame buffers — the model reads the frame buffer and gives it to the board's panel, the
DSI link itself is not simulated beyond the DCS commands panels are initialised with. Cameras:
MIPI-CSI and the ISP (`csi.rs`, below). Storage and WiFi: SDMMC host (0x5008_3000) with the card on the
board, and the ESP-Hosted link to the C6/C5 co-processor (SDIO on most boards): the co-processor
is a second machine whose SDIO slave the P4's SDMMC host talks to.

**Not planned first:** H.264, JPEG, Ethernet MAC, the LP core. USB OTG HS is the shared DWC2
model (device mode and register read-back), so that drivers find the core.

The quick reference of what the board firmware touches is `--log-periph`: the first access to
each register nothing models.

## Known discrepancies

- P4 LEDC: a gamma fade loads its start duty at the first timer overflow after DUTY_START and steps
  from there; when the hardware loads it is not documented.
- Core 1 runs the ROM from reset instead of being held; the strapping value and the eFuse PSRAM
  capacity codes, the LP ADC's voltage-to-code curve (the C6's) and that the ISP takes a gamma or
  camera update at once are guesses; only its UARTs (of all chips) take their time on the line.
- The board's parts catch up with device time when one is due, at least every 100 µs and at every
  read of GPIO_IN, so what an expander drives after an I2C write follows within 100 µs.

## Correctness

Evidence by [level](../../../CONTRIBUTING.md#evidence-levels), after the audit (December 2026); risks in [risks.md](../../../docs/audit/risks.md):

- E5 (manual): lockstep with eager device time on the chatbot and P4X xiaozhi images and both co-processor pairs.
- E5 (manual): every proof of this SoC repeated byte for byte, again, as a branch and from a snapshot saved at a random time and loaded in a new process (`regress.py --twice same+branch+snapshot`, WP3); the exact knobs on its share of 24 proofs on all seven SoCs (`--twice env:...`) ([CONTRIBUTING](../../../CONTRIBUTING.md#determinism)); `crates/m5emu/tests/snapshot.rs` at three points on the P4X Function EV and the P4-WIFI6-Touch-LCD-4B with its C6.
- E5 (manual, nightly): its CPU against Espressif's QEMU, 10^6 instructions (`-M esp32p4`, without Zcmp, Zcmt, the PIE and hardware loops), see [riscv-rv32](../../core/riscv-rv32/README.md#correctness) and [oracle.md](../../../docs/audit/oracle.md).
- E4: 45 proofs ran on it (44 with console checks, 42 with a golden picture). Blocks reached through a model (proofs): ADC 45, CRYPTO 45, DSI 45, EFUSE 45, FLASH_SPI0 45, FLASH_SPI1 45, GPIO 45, HP_SYS 45, HP_SYS_CLKRST 45, INTMTX 45, IO_MUX 45, LP_ADC 45, LP_CLKRST 45, LP_GPIO 45, LP_I2C_ANA_MST 45, LP_SYS 45, LP_TIMER 45, LP_WDT 45, PSRAM_MSPI0 45, PSRAM_MSPI1 45, SDMMC 45, SYSTIMER 45, TIMG0 45, TIMG1 45, UART0 45, USB_SERIAL_JTAG 45, DMAC 43, LP_IOMUX 43, LEDC 40, USB2 40, AHB_DMA 39, I2C1 39, DMA2D 37, UART1 26, I2S0 23, I2S1 16, I2C0 10, AXI_DMA 8, PPA 5, SPI2 4, LP_I2C 2, RMT 2, CSI 1, ISP 1. Blocks without a model (register RAM): KEYMNG 45, LP_ANALOG_PERI 45, LP_PERI 45, LP_UART 45, PMU 45, USB_WRAP 31, UART2 29, UART3 29, UART4 29, 0x50126000 19, REGDMA 15, EMAC 5, AXI_ICM 3, JPEG 1, LP_TSENSOR 1, USB11 1, USBPHY 1. Recorded by `scripts/regress.py --coverage` ([coverage](../../../docs/coverage.json)).
- E3: 21 tests, few per model: DSI 2, CSI 2, 2D-DMA 3, PPA 4 (its output is bounded), the peripherals 7; `tests/coherence.rs`. `tests/register_fuzz.rs`: random register traffic into the peripherals.
- E1: 10 guesses in the code; the P4 entry of the README's known discrepancies.
- E3 (WP1): the register truth test (`tests/regtruth.rs`): 3239 registers its models handle against the esp-pacs SVD with ESP-IDF's access types (`src/regspec.txt`), the differences that stay listed with their reasons in `tests/regtruth.known` ([summary](../../../docs/audit/regtruth.md)); the RTC and timer-group watchdogs bite.
- Gaps: shared CLIC and DMA from the C5 crate ([R16](../../../docs/audit/risks.md#r16)); PMU and LP registers answer from their descriptions only ([R8](../../../docs/audit/risks.md#r8)); caches are not storage, so missing cache write-backs around DMA go unnoticed (`tests/coherence.rs`, [R17](../../../docs/audit/risks.md#r17)).

## Datasheets

- [Datasheet](https://www.espressif.com/sites/default/files/documentation/esp32-p4_datasheet_en.pdf)
- [Technical reference manual (register map)](https://www.espressif.com/sites/default/files/documentation/esp32-p4_technical_reference_manual_en.pdf)
- [Product page](https://www.espressif.com/en/products/socs/esp32-p4)

## Reference drivers

- [esp-idf: components/soc/esp32p4](https://github.com/espressif/esp-idf/tree/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32p4) (register headers, soc_caps.h)
- [esp-rs/esp-hal: esp-metadata/devices](https://github.com/esp-rs/esp-hal/tree/c2a815462da3d8a1091ca64a7fc6fca7c4aad1a8/esp-metadata/devices) (per-chip peripheral metadata)
- [espressif/qemu: hw/riscv/esp32p4.c](https://github.com/espressif/qemu/blob/093b0c343e5457f16ead57d89cf2a75361cf3acf/hw/riscv/esp32p4.c) (a working machine model)
- [espressif/esp-hosted-mcu](https://github.com/espressif/esp-hosted-mcu/blob/d064eadda3c4d9395d65ecc952affd87d395f68c/README.md)

## Devices using it (11 families, 11 variants)

[espressif/esp32_p4_function_ev_board](../../../devices/espressif/src/esp32_p4_function_ev_board), [m5stack/corep4x](../../../devices/m5stack/src/corep4x), [m5stack/tab5](../../../devices/m5stack/src/tab5), [guition/jc1060p470](../../../devices/guition/src/jc1060p470), [waveshare/esp32_p4_86_panel](../../../devices/waveshare/src/esp32_p4_86_panel), [waveshare/esp32_p4_nano](../../../devices/waveshare/src/esp32_p4_nano), [waveshare/esp32_p4_wifi6_touch_lcd](../../../devices/waveshare/src/esp32_p4_wifi6_touch_lcd), [waveshare/esp32_p4_wifi6_touch_lcd_3_5](../../../devices/waveshare/src/esp32_p4_wifi6_touch_lcd_3_5), [wireless_tag/wtp4c5mp07s](../../../devices/wireless_tag/src/wtp4c5mp07s), [guition/jc4880p443](../../../devices/guition/src/jc4880p443), [lilygo/t_display_p4](../../../devices/lilygo/src/t_display_p4)

## State

xiaozhi v2.6.0 for the ESP32-P4-Function-EV-Board (`p4` build, ESP-IDF v6.1) on the rev0 ROM: the
ROM prints its banner (`ESP-ROM:esp32p4-20230811`) and loads the bootloader; the bootloader
configures the PLLs through the analog I2C master and loads the app; the app finds the 32 MB HEX
PSRAM, copies its code and read-only data into PSRAM (`mmu_psram: .text xip on psram`), starts
core 1 ("Multicore app"), runs at 360 MHz on both CLICs, sets up its heaps and the flash in QIO,
and stops in ESP-Hosted's start (`sdio_mempool_create`: "mempool create failed: no mem").
That stop is the firmware's own: ESP-Hosted v2.13.1 creates its two DMA pools (25 and 31 blocks
of 1536 bytes, 86 KB) from a C++ constructor, before `main_task` enables the L2MEM heaps above the
ROM stack (`heap_caps_enable_nonos_stack_heaps`, a pre-app-main handler); on v1 silicon only
RETENT_RAM (67 KB, below the ROM stack at 0x4FF3_AFC0) is registered then, and the second pool
does not fit. On v3 the ROM stack sits at 0x4FFB_CFC0 and RETENT_RAM is large enough
(`components/heap/port/esp32p4/memory_layout.c`, `sdio_drv.c` `bus_init_internal`).

Modelled: both cores (RV32IMAFC, Zc*, the hardware loops, PIE; the CLIC per core, chosen by the core
that accesses it), the interrupt matrix of each core, HP_SYS software interrupts,
HP_SYS_CLKRST strobes and PLL calibration, LP_SYS/LP_CLKRST/LP_TIMER/LP_WDT (reset cause,
software reset, core 1's boot address, RTC time), eFuse chip revision and PSRAM capacity, the
flash and PSRAM MSPI (commands, the HEX PSRAM's mode registers, both MMUs, the uncached aliases),
the cache controller's operations and sizes, UART0/1, USB-Serial/JTAG, systimer, timer groups,
GP-SPI2 (its transfers reach the board's SPI bus with the pads the GPIO matrix gives its signals, its data through the AXI DMA: `esp32c5::periph::AxiDma`, the C5's GDMA model behind the AXI layout of `axi_dma_reg.h`), I2C0, SHA/AES/RSA, the analog I2C master, the SD/MMC host (`esp_periph::sdmmc`, commands
and IDMAC descriptors, completing at once), the `EXT_ILL` CSR that tells FreeRTOS which
coprocessor an illegal instruction wanted, LR/SC between the two cores (SC compares the
reserved word with the value LR loaded, as QEMU does), the older CLIC of silicon before v3
(mintstatus at CSR 0x346, the threshold in the memory-mapped CLIC_INT_THRESH, ESP-IDF
`soc/esp32p4/include/soc/interrupt_reg.h`), I2C0/1 with their pads from the GPIO matrix, LP I2C
(HP I2C's registers, its pads among GPIO 0..15 from the LP GPIO matrix and LP_IOMUX), the
flash chip's JEDEC ID from the device and the 4-byte-address flash commands above 16 MB, a
co-processor on the SD host (`esp_soc::coproc`: its machine runs in turns with this one, its
enable follows a GPIO), I2S0..2 through the AHB DMA (the C5's GDMA model) with the clock dividers
mirrored from HP_SYS_CLKRST (I2S1 only so far), and the display path (`dsi.rs`): the
DSI host's generic packets to the panel and its answers back, the D-PHY lock, the DW_GDMA
linked lists that carry a frame to the bridge at 60 Hz with their block interrupts, the
bridge's input format (RGB565, RGB888, YUV422, gray: `PIXEL_TYPE`), the 2D-DMA (`dma2d.rs`:
three TX and two RX channels before v3, four and three on v3 with their interrupt sources 133 and
134; memory-to-memory transfers between sibling channels, RX n with `IN_MEM_TRANS_EN` taking TX n
as ESP-IDF's `DMA2D_CHANNEL_FUNCTION_FLAG_SIBLING` pairs them; the RGB565/RGB888/YUV conversions
and byte scrambles of the TX and RX channels) and the PPA (`ppa.rs`: scale-rotate-mirror, blend
and fill, fed by the 2D-DMA's `PERI_SEL` 1, 2 and 3).

Cameras (`csi.rs`): the MIPI-CSI bridge and the ISP. A DW_GDMA channel that reads the bridge's
window (`MIPI_CSI_BRG_MEM_BASE`, contiguous block, the bridge as flow controller) receives the
board camera's next frame a frame time after it starts (30 frames a second, a guess), converted
by the ISP from the sensor's RAW Bayer pixels as `CNTL` and `FRAME_CFG` say (RAW8/10/12 in,
2 × 2-cell demosaicing, RGB565/RGB888/YUV422/YUV420/RAW8 out); ESP-IDF's camera controller
(`esp_cam_ctlr_csi.c`) re-arms the channel for the next frame in its transfer-done callback.
The D-PHY and the CSI-2 host are configured open loop and are not modelled beyond their
registers. On the Function EV board the SC2336 answers on the board's I2C bus (0x30); ESP-IDF
v5.5's `mipi_isp_dsi` example shows its picture on the EK79007. The SAR ADC reports finished conversions while its timer runs (ESP-IDF v5.5's
bootloader waits for one before it seeds the RNG); its conversions are not modelled. The LP SAR
ADC's one-shot path (LP_ADC, which ESP-IDF's `adc_oneshot` drives) converts at once the voltage
the host puts on the pad (ADC1 on GPIO 16-23, ADC2 on GPIO 49-54). UART0/1 send each byte in its
frame's time at their baud, their source clocks read from HP_SYS_CLKRST, so a console that logs
a lot slows the firmware as on silicon (Guition's JC4880P443 factory demo needs that pace).

The panels of the Function EV boards show the Brookesia chatbot's picture on both silicon
revisions: its LVGL flushes go through ESP-IDF's DPI draw hook, which copies each area into the
PSRAM frame buffer with the 2D-DMA (`async_color_convert_dma2d.c`). That copy had never completed
before (the model paired channels by equal `PERI_SEL`, which ESP-IDF never gives siblings: TX ids
are 4..7, RX ids 3..7, `soc/dma2d_channel.h`), so the chatbot timed out waiting for each draw.
With the board's C6 running an ESP-Hosted 2.13.1 slave the link comes up and the chatbot shows its
SoftAP provisioning QR code.

v3 silicon (`--device esp32-p4x-function-ev-board`, the `p4x` build on the rev300 ROM, eFuses
v3.1): the ROM prints `ESP-ROM:esp32p4-eco5-20250430`, the bootloader loads the app (its header
accepts v3.1..v3.99 only), and the app gets further than on v1: ESP-Hosted's pools fit in the 420 KB
RETENT_RAM, its SDIO tasks start on the SDMMC host (nothing answers in slot 1 yet), `app_main`
runs, the EK79007 panel is initialised over MIPI-DSI (DCS packets reach the panel model) and
LVGL starts; it then fails to allocate its 100 KB rotation buffer in internal DMA-capable RAM
(`lvgl_port_add_disp_priv`: "Not enough memory for LVGL buffer (rotation buffer)"). On that
error the port frees the display's context but returns the display it created (esp_lvgl_port
`lvgl_port_add_disp_priv`, label `err`), so the first flush works on freed memory: ESP-IDF's
2D-DMA copy refuses its window ("source cache sync failed": `esp_cache_msync` rejects a range
outside the cacheable windows, `cache_ll_vaddr_to_cache_level_id`) and then asserts on the freed
semaphore. The cache-sync failure is a consequence of the allocation failure, not a model
difference of its own. Not understood yet: whether internal RAM is
consumed differently than on silicon, or the firmware is short of it there too.

PIE (`riscv-rv32/src/pie.rs`): every instruction of both versions decodes and disassembles from
Espressif's own instruction descriptions (`scripts/piegen.py` turns LLVM's `RISCVInstrInfoESPV.td`
into `pie_table.rs`; 87,000 PIE instructions of the two apps match objdump); loads, stores, QACC/XACC
multiply-accumulate, shifts out of QACC, saturating lane arithmetic, zip/unzip/extend, the
unaligned-load pair and the register moves execute as the TRM's Operation sections (§ 4.7.2)
say. The FFT, complex-multiply, compare and the remaining families stop the machine with their
name.

Missing, in the order the firmware needs it: the rotation buffer above, the remaining PIE
families, I2S, the rest of v3, timing (v3 runs at 400 MHz but is counted at 360).
The register differences of v3 (`register/hw_ver3`) have not been needed so far.

On the Waveshare ESP32-P4-WIFI6-Touch-LCD-4B (v1.x) with its factory image and the board's
ESP32-C6 running `esp_hosted-3.0.10.bin`: the panel is identified (ST7703 by its RDDID) and
initialised, LVGL and the GT911 start, SPIFFS mounts from above 16 MB, the C6 reaches ESP-Hosted's
SDIO slave, and the P4's host side completes card init, opens the data path and negotiates the
protocol with it (versions 3.0.10 on both); audio starts on I2S1 through the AHB DMA with the
ES8311 and ES7210, and the Brookesia UI loads to its home screen (the SD card slot is empty and
the Ethernet MAC is not modelled). Through Settings → WLAN (touch input from a `--script`) the
C6 scans, the access point is chosen and its passphrase typed on the on-screen keyboard, and the
C6 associates, the P4 gets its address by DHCP over ESP-Hosted and syncs its clock by SNTP
through the NAT.

The stall the UI had at "Finishing setup" was the SDIO interrupt pad: ESP-IDF reads the GPIO
that carries the slot's DAT1 before it waits for a card interrupt
(`sdmmc_host_io_int_wait`), and that pad read low, so ESP-Hosted's `sdio_read` task (priority
22, core 0) went round its loop without end and starved `app_main`. The pad now follows the
card: high (the board's pull-up) unless the card interrupts. The host's SDIO interrupt status
is set on DAT1's falling edge, as on silicon.

Co-processor pairings: the 4B's (P4 host and C6 slave both ESP-Hosted 3.0.10) runs Wi-Fi end to
end, and so do the XC and X sizes (3.4C, 4C, 7, 8, 10.1; v3 silicon) with their ESP-Hosted 1.x host
and a 1.4.7 slave built from source (`scripts/esp-hosted/build.sh`), as Waveshare publishes none. Wireless-Tag's WTP4C5MP07S (P4 factory image with host 3.0.7, the
C5's network adapter 2.0.13) also runs Wi-Fi end to end, through its settings page. The Function EV board has its C6 on slot 1 (enable on GPIO 54);
Espressif publishes its ESP-Hosted slave as source only, and a C6 slave built from esp-hosted-mcu
v2.13.1 (`slave/`, defaults: SDIO streaming) boots there to its SDIO slave. Neither EV-board image
brings the link up yet: xiaozhi (host 2.13.1) panics on the LVGL rotation buffer below before
its transport starts, and the Brookesia chatbot starts ESP-Hosted's SDIO tasks but connects to the
slave only once Wi-Fi is used, which needs provisioning through a touch panel the EV board model
does not have yet.

The LVGL rotation-buffer failure of xiaozhi on the P4X board: the heap regions are the ones the
firmware computes and prints from its own memory layout (`heap/port/esp32p4/memory_layout.c` at
its ESP-IDF commit f0114250: RETENT_RAM up to the ROM stack, the L2MEM above it enabled only after
the scheduler starts, PSRAM without `MALLOC_CAP_DMA` in `esp_psram.c`), so they match silicon; the
internal DMA-capable requests before the failure (ESP-Hosted's 86 KB, the 100 KB DMA reserve pool,
two 100 KB LVGL buffers, task stacks) add up to more than the 438 KB there are. It looks like the
firmware's own shortage, not a model difference.

The board's chips run in emulated time on the P4, as on the C6: the bus delivers what they drive
when one of them is due, at least every 100 µs, and whenever the firmware reads GPIO_IN, and its
next deadline bounds device time. The Tab5's GT911 had then not been found: the board resets it
through the expander without driving INT, and the model latched address 0x5D from an undriven
line; the board's pull-up on INT (the strap the firmware's probe of 0x14 implies) is now what an
undriven interrupt line reads at the end of reset (`board-kit`, `with_pull`).

A co-processor that ESP-Hosted's host restarts with its reset pulse comes back up: the CoreP4X
(enable on GPIO 42) and the boards whose enable is GPIO 54, which the GPIO model now reaches (55
pads; the P4's pin, input- and output-selection registers sit at 0x74, 0x158 and 0x558, `P4Gpio`).
Three things had kept the restarted C6 down: its reset kept its SDIO slave's link to the host
(the card was replaced by one on no lines), it kept the LP domain, which a power-on reset clears,
and the ROM's own variables (`heap_tlsf_table_ptr`, `coexist_funcs`: ESP-IDF fills the latter
only while it reads NULL) kept the values the last boot's app left in them; every reset now puts
the ROM's variable span back as the ROM boots with it.

A co-processor's enable may also be a line the board drives rather than a P4 pin (the
T-Display-P4's C6 on the XL9535's IO14): its wiring names `coproc::BOARD_ENABLE`, and the bus
asks the board (`BoardModel::coprocessor_enable`) each time its parts catch up.

LEDC (0x500D_3000, source 52) is the shared model in the P4's layout: eight channels with the
C6's 20-bit timers and 25-bit duty, its clock from HP_SYS_CLKRST_PERI_CLK_CTRL22 (XTAL, RC_FAST,
PLL_F80M), and the gamma fades (`LEDC_CHn_GAMMA_CONF`, the gamma RAM at 0x400) stepped at the
timer's overflows, ending with DUTY_CHNG_END: LilygoBox fades the T-Display-P4's backlight in
with `LEDC_FADE_WAIT_DONE` and waited for ever without it. Its PWM does not reach the board yet.

Known discrepancies: core 1 runs the ROM from reset and waits for its boot address, where silicon
holds it until HP_SYS_CLKRST releases it (the same software-visible effect, more host time);
the strapping register reads 0x08 (SPI boot) and `PSRAM_CAP` codes are guesses; the cache
controller completes everything at once and keeps no contents; an LEDC fade loads its start
duty at the first overflow after DUTY_START and counts its steps from there (when the hardware
loads it is not documented); the LP ADC turns a voltage into a code by the C6's calibration
curve, as none for the P4 is at hand; the ISP takes a new gamma curve or camera configuration
(`GAMMA_UPDATE`, `CAM_UPDATE_REG`) at once, where silicon's moment is undocumented.
