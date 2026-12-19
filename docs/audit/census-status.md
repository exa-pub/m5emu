# Unmodelled-register census: what was done about it

The status of the registers in [census.md](census.md) (generated, WP1, 2026-12-19: all 480
proofs, 6953 distinct registers that reached a block without a model or a modelled device's
fallback storage). Kept by hand; regenerate the census with `python3 scripts/census.py run -j 4`
and `python3 scripts/census.py report`.

## Modelled in WP1

| What | SoCs | Before | Now |
| --- | --- | --- | --- |
| RTC watchdog (RTC_CNTL WDTCONFIG0.. / LP_WDT / RTC_WDT) | ESP32, C5, C6, P4, S31 | plain storage: never bit | `esp_periph::rwdt` (the S3's and C3's, shared); reset values from the SVDs |
| Timer-group watchdog (TIMG WDTCONFIG0..WDTWPROTECT) | all | plain storage: ESP-IDF's interrupt and task watchdogs never fired | `esp_periph::mwdt`, interrupt routed to TGn_WDT, resets with the ROM's TG0WDT/TG1WDT causes; clocked from ESP-IDF's default source |
| Every register no model handles | all | read back what was written (the ESP32: 0) | reset value until written, read-only bits at reset, write-only and reserved bits 0 (`esp_periph::mmio`, from `regspec.txt`) |
| TIMG TxCONFIG, SYSTIMER CONF, GDMA PERI_SEL and LINK reset values | all | 0 | the SVDs' (found by the register truth test) |

The census run itself found two consequences of answering from the descriptions, fixed in
`b97d6b66`: the timer-group watchdog of the RISC-V chips is clocked from the crystal (it ran
twice too fast and bit the Tab5's ESPHome image), and the S3's peripherals must be out of reset
when their clocks are preset on (esp32-camera on the S3-EYE, XIAO Sense, LCD-EV-2).

## Harmless: the value read is what the firmware expects

The non-radio registers read from fallback storage by every proof of a SoC, with what they read
(reset values from the SVDs unless noted):

| Register | SoCs | Read | Why it does not steer the firmware wrongly |
| --- | --- | --- | --- |
| UARTn.FSM_STATUS | S3, C3, C5, C6, P4, S31 | 0 | transmitter and receiver idle, which drivers wait for |
| TIMG0.RTCCALICFG2 | S3, C3, C5, C6, P4, S31 | 0xffffff98 | TIMEOUT (bit 0) clear: the RTC calibration did not time out |
| RTC_CNTL.RTC_RESET_STATE, DIG_ISO, BROWN_OUT, SWD_CONF | ESP32, S3, C3 | the model's or the reset values | read-modify-written by the ROM and bootloader; nothing waits on them |
| SPIn.SPI_MEM_CTRL2, USER, USER1, MISC, FLASH_SUS_CTRL, SMEM_AXI_ADDR_CTRL | all | reset values | flash and PSRAM controller configuration; the AXI FIFO empty bits read set |
| SPI0+0x24/0x28 (undescribed) | S3, C3, C5, C6, P4, S31 | 0 | read-modify-written by the ROM's `SPI_init`, no fields in the SVD |
| ASSIST_DEBUG / BUS_MONITOR PDEBUGPC, DEBUG_MODE | S3, C3, C5, C6 | 0 | read by the panic handler only |
| KEYMNG.STATE | C5, P4, S31 | 0 | the key manager idle |
| HP_SYS.HP_CPU_CORESTALLED_ST | S31 | 0 | no core stalled |
| PMU.HP_ACTIVE_HP_REGULATOR0 | C5, C6, S31 | reset value | regulator configuration, read-modify-written |
| LP_WDT.SWD_CONFIG | C5, C6, P4, S31 | reset value | the super watchdog is not modelled (README known discrepancies) |
| IO_MUX+0x204.. (undescribed) | P4 | 0 | pad configuration words without fields in the SVD |

## Not described: the radios

Most registers of the census belong to blocks no SVD describes: the WiFi MAC, the baseband and
front end (NRX, FE, FE2, BB, PHYA, MODEM, MODEM_PWR, WDEV), the analog I2C master (ANA, I2C_MST,
I2C_ANA_MST, RTC_I2C) and the Bluetooth controller (BT, RWBT). ESP-IDF's binary radio libraries
program them; the models answer what the libraries poll for (the WiFi MAC adapters, the FE "IQ
estimation done" bit, NRX's done bits on the ESP32) and keep the rest as storage. There is no
public description to check them against; [R8](risks.md#r8) keeps them as the residual risk.
