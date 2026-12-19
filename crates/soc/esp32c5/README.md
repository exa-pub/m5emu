# ESP32-C5

Espressif SoC.

Also listed in the research as: ESP32-C5 (co-processor) (radio co-processor).

## For the model

- Also a Wi-Fi co-processor of ESP32-P4 boards via ESP-Hosted (SDIO, SPI or UART; [esp-hosted-mcu README](https://github.com/espressif/esp-hosted-mcu/blob/d064eadda3c4d9395d65ecc952affd87d395f68c/README.md#L109-L131)). Which bus a board uses is per board.
- Single-core RISC-V, up to 240 MHz (160 MHz with flash encryption, silicon errata) ([toolchain](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/tools/cmake/toolchain-esp32c5.cmake#L1), [Kconfig.cpu](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/esp_system/port/soc/esp32c5/Kconfig.cpu#L1-L24), [soc_caps.h](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32c5/include/soc/soc_caps.h#L163)).
- Dual-band (2.4 + 5 GHz) Wi-Fi 6, BLE, 802.15.4 ([soc_caps.h](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32c5/include/soc/soc_caps.h#L44-L99), [Wi-Fi 6 / 5G](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32c5/include/soc/soc_caps.h#L621-L627)).
- m5emu models it in this crate ([src](src)): the core (RV32IMAC) takes its interrupts from a CLIC, as the C5 has no PLIC/INTPRI; the C6's IP is reused where the registers are the C6's (compared header by header); PSRAM sits behind the same 512-entry MMU as the flash (`ext_mem_defs.h`). The device [waveshare/esp32_c5_touch_lcd_1_69](../../../devices/waveshare/src/esp32_c5_touch_lcd_1_69) uses it.
- Mask ROM: `esp32c5_rev100_rom.elf` (wafer v1.x, the production silicon; `rev0` is the engineering sample) from [esp-rom-elfs 20260528](https://github.com/espressif/esp-rom-elfs/releases/tag/20260528). The second-stage bootloader is at flash offset 0x2000.

## What real firmware does on it

xiaozhi v2.6.0 for the ESP32-C5-Touch-LCD-1.69 (ESP-IDF v6.1): the ROM prints its banner and
loads the bootloader; the bootloader (built without logging) loads the app; the app finds the
8 MB PSRAM and the flash in QIO mode, starts FreeRTOS on the CLIC, talks to the board's TCA9554,
BQ27220, CST816S and ES8311 over I2C, sets the backlight through LEDC, opens I2S for the codec
(the start sound plays), runs the PHY calibration, starts WiFi (station + soft-AP: beacons of
`Xiaozhi-xxxx`, probe requests the emulated access point answers) and shows its UI in WiFi
configuration mode, as a board without saved credentials does. The BQ27220's unseal is
rejected by the chip model, which costs 8 s at start.

## Modelled

CLIC (levels, thresholds, hardware vectoring, level/edge pending), interrupt matrix (84 sources,
6-bit routes), INTPRI software interrupts, UART0/1, USB-Serial/JTAG, systimer, timer groups,
SPI0/1 (flash and PSRAM commands, the MMU registers), GP-SPI2 with the AHB DMA (separate
link-address registers), GPIO matrix (the C5's register layout) and IO_MUX, eFuse (chip revision,
PSRAM capacity), PCR (ready bits, clock fields), LP_CLKRST/LP_AON/LP_TIMER/LP_WDT, the analog I2C
masters, SHA/AES/RSA, the RNG, the cache controller's operation-done bits, LEDC (clock from
PCR), I2S0 with DMA (the S3's model), the PHY's calibration handshakes in MODEM0 and the WiFi MAC
(the C6's model, on the world's air).

## Known discrepancies

- The strapping register reads 0x18 (SPI boot); the value is a guess from the ROM's decoding.
- `PCR_SYSCLK_FREQ_QUERY_0` reads SPLL 480 MHz and FOSC 20 MHz; the register header's defaults
  differ and are probably not what silicon reports.
- An edge-triggered CLIC interrupt stays pending until software clears it; whether the C5's
  CLIC clears it on hardware vectoring is not documented.
- The WiFi MAC is taken to be the C6's (same `hal_init` handshake), except where the C5's
  library was read:
  - the 64-byte receive header of MAC version 3 (`esp_wifi_rxctrl_t` in ESP-IDF's
    `esp_wifi_he_types.h`);
  - the transmit result word at 0x600A_5514 - 120 × queue (`hal_mac_get_txq_complete`);
  - the PLCP1 word's format bits 26:25 (1 HT, 2 HE, 3 VHT; `mac_tx_set_plcp1`);
  - the HT Control field of a +HTC frame, which the MAC inserts after QoS Control (the
    descriptor's frame has none; the C6's has it);
  - the channel the radio is on: the carrier frequency `phy_nrx_freq_set` (libphy) writes as
    round((2^31 - 1) / f / 8) into 0x600A_7848 at every channel change, 2.4 and 5 GHz
    (`src/wifi.rs`, `rf_channel`). ESP-IDF v5.5's `tcp_upload` associates in HE20 on channel 36.

  The PHY handshakes in `src/modem.rs` were read off the PHY library's polling loops.
  Calibration ends with no signal, and the channel switch reports done at once.
- The BLE controller runs on the C6's baseband model (`esp32c6::ble_bb`; `src/bt.rs`): the
  same `libble_app` functions drive the same registers and structures on both chips (compared
  instruction by instruction: `r_ble_phy_isr`, `r_ble_lll_sched_run`, `r_ble_phy_init`, which
  allocates interrupt source 4 here too), with the C6's guesses (see the C6's README); the
  modem's LP timer at 0x600A_D000 and the AES engine and resolving-list search (0x600A_9800)
  are the C6's models as well. ESP-IDF v5.5's `bleprph` advertises with extended PDUs, the
  world's central connects, discovers and reads (`bleprph-own`), and a NimBLE observer hears the
  world's advertisers (`ble-scan-own`), without `--ble`; `--ble` with the application's ELF
  still puts the packet-level controller (the C6's, `esp32c6::ble`) at its native transport.
  No 802.15.4, no timing model: one cycle per
  instruction at 240 MHz, flash and PSRAM as fast as SRAM.
- ESP32-C5: the strapping value (0x18, SPI boot), the SPLL and FOSC frequencies PCR reports, that an
  edge-triggered CLIC interrupt stays pending until software clears it, and that the PHY's channel
  switch reports done at once are guesses; see [crates/soc/esp32c5/README.md](README.md).
- BLE: the controller's microsecond clock and the modem LP timer it sleeps by are read off the
  controller's polling loops; their units (1 µs, 100 kHz) and how the LP timer reports an edge or a
  target are guesses.
- Not modelled: 802.15.4 and the timing model (the C5 has WiFi and BLE, its own controller as the
  C6's).

## Correctness

Evidence by [level](../../../CONTRIBUTING.md#evidence-levels), after the audit (December 2026); risks in [risks.md](../../../docs/audit/risks.md):

- E5 (manual): lockstep with eager device time on the factory image and the WTP4C5MP07S pair.
- E5 (manual): every proof of this SoC repeated byte for byte, again, as a branch and from a snapshot saved at a random time and loaded in a new process (`regress.py --twice same+branch+snapshot`, WP3); the exact knobs on its share of 24 proofs on all seven SoCs (`--twice env:...`) ([CONTRIBUTING](../../../CONTRIBUTING.md#determinism)); `crates/m5emu/tests/snapshot.rs` at three points on the C5-Touch-LCD-1.69.
- E4: 17 proofs ran on it, 2 of them as a co-processor (14 with console checks, 9 with a golden picture). Blocks reached through a model (proofs): APB_SARADC 17, BUS_MONITOR 17, CACHE 17, GPIO/GPIO_EXT 17, INTMTX 17, INTPRI 17, IO_MUX 17, LP_AON/LP_UART/LP_I2C/LP_WDT 17, LP_I2C_ANA_MST/LPPERI/LP_ANA 17, LP_IO_MUX/LP_GPIO/EFUSE/OTP_DEBUG 17, MODEM_PWR1 17, PCR 17, PMU/LP_CLKRST/LP_TIMER 17, SHA 17, SPIMEM0 17, SPIMEM1 17, SYSTIMER 17, TIMG0 17, TIMG1 17, UART0 17, USB_SERIAL_JTAG 17, MODEM0 14, AHB_DMA 12, I2C 9, I2S 8, SPI2 8, MODEM_PWR0 4, AES 3, LEDC 3, HINF 2, RMT 2, SLC 2, SLCHOST 2. Blocks without a model (register RAM): HP_APM 17, HP_SYSTEM 17, HUK/LP_TEE/LP_APM 17, KEYMNG 17, LP_I2C_ANA_MST/LPPERI/LP_ANA 17, MODEM0 17, MODEM_PWR1 17, PMU/LP_CLKRST/LP_TIMER 17, TEE 17, MODEM_PWR0 12, CPU_APM 9, LP_AON/LP_UART/LP_I2C/LP_WDT 9, LP_IO_MUX/LP_GPIO/EFUSE/OTP_DEBUG 9. Recorded by `scripts/regress.py --coverage` ([coverage](../../../docs/coverage.json)).
- E3: 6 tests: the CLIC and the AHB/AXI DMA, which the P4 and S31 reuse, are nearly untested.
- E1: 8 guesses in the code; the entries under Known discrepancies.
- E3 (WP1): the register truth test (`tests/regtruth.rs`): 1499 registers its models handle against the esp-pacs SVD with ESP-IDF's access types (`src/regspec.txt`), the differences that stay listed with their reasons in `tests/regtruth.known` ([summary](../../../docs/audit/regtruth.md)); the RTC and timer-group watchdogs bite.
- E3 (robustness): `tests/register_fuzz.rs`; IN_LINK RESTART goes on where the channel stopped, as the GDMA's (`periph.rs` test); the DMA walks are `esp_periph`'s.
- Gaps: OUT_LINK RESTART still reloads the list's head, as the shared GDMA model does, where the TRM says "from the last address" ([R5](../../../docs/audit/risks.md#r5)).

## Datasheets

- [Datasheet](https://www.espressif.com/sites/default/files/documentation/esp32-c5_datasheet_en.pdf)
- [Technical reference manual (register map)](https://www.espressif.com/sites/default/files/documentation/esp32-c5_technical_reference_manual_en.pdf)
- [Product page](https://www.espressif.com/en/products/socs/esp32-c5)

## Reference drivers

- [esp-idf: components/soc/esp32c5](https://github.com/espressif/esp-idf/tree/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32c5) (register headers, soc_caps.h)
- [esp-rs/esp-hal: esp-metadata/devices](https://github.com/esp-rs/esp-hal/tree/c2a815462da3d8a1091ca64a7fc6fca7c4aad1a8/esp-metadata/devices) (per-chip peripheral metadata)
- [espressif/qemu: hw/riscv/esp32c5.c](https://github.com/espressif/qemu/blob/093b0c343e5457f16ead57d89cf2a75361cf3acf/hw/riscv/esp32c5.c) (a working machine model)
- [espressif/esp-hosted-mcu](https://github.com/espressif/esp-hosted-mcu/blob/d064eadda3c4d9395d65ecc952affd87d395f68c/README.md)

## Devices using it (7 families, 7 variants)

[espressif/esp_sensairshuttle](../../../devices/espressif/src/esp_sensairshuttle), [espressif/esp_spot](../../../devices/espressif/src/esp_spot), [movecall/moji2](../../../devices/movecall/src/moji2), [waveshare/esp32_c5_touch_lcd_1_69](../../../devices/waveshare/src/esp32_c5_touch_lcd_1_69), [waveshare/esp32_c5_touch_lcd_2_8](../../../devices/waveshare/src/esp32_c5_touch_lcd_2_8), [waveshare/esp32_c5_touch_lcd_3_5](../../../devices/waveshare/src/esp32_c5_touch_lcd_3_5), [wireless_tag/wtp4c5mp07s](../../../devices/wireless_tag/src/wtp4c5mp07s)

As a co-processor: the C6's SDIO slave (`esp_periph::sdio_slave`) at the same addresses (HINF,
SLC, SLCHOST at 0x6001_6000..0x6001_8FFF; SLC0 is interrupt source 69). On the Wireless-Tag
WTP4C5MP07S the vendor's ESP-Hosted slave (`c5-slave.network_adapter`, a merged image) boots
from the ROM through its bootloader, initialises BT and the PHY, and serves the P4 over
ESP-Hosted: the factory UI's Wi-Fi settings scan through it (2.4 and 5 GHz) and join the
world's access point, and the P4 gets its address over the link.
