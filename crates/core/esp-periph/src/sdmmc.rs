//! The SD/MMC host controller (SDHOST, a Synopsys DesignWare Mobile Storage Host) with nothing
//! answering on its bus: an empty slot. Stub: enough of the controller for a driver to bring it
//! up and to find no card quickly, as it would on a board whose card the emulator does not carry
//! on this interface.
//!
//! Registers (ESP-IDF `soc/sdmmc_struct.h` of the ESP32 and ESP32-S3, and the host driver
//! `sdmmc_host.c` / `sdmmc_transaction.c` that drives them):
//! - CTRL 000h: CONTROLLER_RESET b0, FIFO_RESET b1, DMA_RESET b2 clear themselves once the
//!   reset is done (`sdmmc_host_reset` polls them); INT_ENABLE b4 gates the interrupt output;
//! - CMD 02Ch: START_COMMAND b31 clears itself when the controller has taken the command;
//!   with UPDATE_CLOCK_REGISTERS_ONLY b21 it only loads the clock registers
//!   (`sdmmc_host_clock_update_command` polls START_COMMAND); RESPONSE_EXPECT b6 (a response
//!   timeout without it trips an assertion in `process_command_response`);
//! - INTMASK 024h, MINTSTS 040h (= RINTSTS & INTMASK), RINTSTS 044h (write 1 to clear): COMMAND
//!   DONE b2, RESPONSE TIMEOUT b8;
//! - STATUS 048h: FIFO_EMPTY b2, the command and data state machines idle, DATA_BUSY b9 clear;
//! - IDSTS 08Ch / IDINTEN 090h of the internal DMA, which never runs here.
//!
//! A command is answered as no card answers it: COMMAND DONE, with RESPONSE TIMEOUT when it
//! expects a response, and the
//! driver reports ESP_ERR_TIMEOUT. Without this the host reset never completed and IDF's driver
//! busy-waited for seconds. Guesses: the reset value of STATUS (FIFO empty, idle) and that a
//! command completes at once.
use crate::device::{Device, WriteEffect};
use crate::regram::RegRam;

const CTRL: u32 = 0x000;
const INTMASK: u32 = 0x024;
const CMD: u32 = 0x02c;
const MINTSTS: u32 = 0x040;
const RINTSTS: u32 = 0x044;
const STATUS: u32 = 0x048;
const IDSTS: u32 = 0x08c;
const IDINTEN: u32 = 0x090;

const INT_CMD_DONE: u32 = 1 << 2;
const INT_RESP_TIMEOUT: u32 = 1 << 8;

pub struct Sdmmc { ram: RegRam, rintsts: u32, commands: u64 }

impl Default for Sdmmc { fn default() -> Self { Self::new() } }

impl Sdmmc {
    pub fn new() -> Self { Sdmmc { ram: RegRam::new(), rintsts: 0, commands: 0 } }
    /// Commands the firmware sent (none was answered).
    pub fn commands(&self) -> u64 { self.commands }
    fn interrupt(&self) -> bool {
        let ctrl = self.ram.read(CTRL);
        let dma = self.ram.read(IDSTS) & self.ram.read(IDINTEN) & 0x3ff != 0;
        ctrl & (1 << 4) != 0 && (self.rintsts & self.ram.read(INTMASK) != 0 || dma)
    }
}

impl Device for Sdmmc {
    fn read(&mut self, off: u32) -> u32 {
        match off & 0xffc {
            MINTSTS => self.rintsts & self.ram.read(INTMASK),
            RINTSTS => self.rintsts,
            // FIFO empty, command FSM idle, data not busy
            STATUS => 1 << 2,
            o => self.ram.read(o),
        }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        match off & 0xffc {
            // the resets complete at once
            CTRL => self.ram.write(CTRL, v & !0x7),
            CMD => {
                if v & (1 << 31) != 0 && v & (1 << 21) == 0 {
                    self.commands += 1;
                    // RESPONSE_EXPECT b6: only a command that expects a response can miss one
                    self.rintsts |= INT_CMD_DONE | if v & (1 << 6) != 0 { INT_RESP_TIMEOUT } else { 0 };
                }
                self.ram.write(CMD, v & !(1 << 31));
            }
            RINTSTS => self.rintsts &= !v,
            IDSTS => { let s = self.ram.read(IDSTS) & !v; self.ram.write(IDSTS, s); }
            MINTSTS | STATUS => {}
            o => self.ram.write(o, v),
        }
        WriteEffect::NONE
    }
    fn irq_sources(&self) -> u64 { self.interrupt() as u64 }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// sdmmc_host_reset, the clock update and a CMD0 as IDF's driver issues them.
    #[test]
    fn the_host_comes_up_and_finds_no_card() {
        let mut h = Sdmmc::new();
        h.write(CTRL, 0x7);
        assert_eq!(h.read(CTRL) & 0x7, 0, "resets complete");
        h.write(CMD, 1 << 31 | 1 << 21 | 1 << 13);
        assert_eq!(h.read(CMD) >> 31, 0, "clock update taken");
        assert_eq!(h.read(RINTSTS), 0, "a clock update raises nothing");
        h.write(CTRL, 1 << 4);
        h.write(INTMASK, 0xffff);
        assert_eq!(h.irq_sources(), 0);
        h.write(CMD, 1 << 31 | 1 << 15);              // CMD0, send initialisation, no response
        assert_eq!(h.read(RINTSTS), INT_CMD_DONE);
        h.write(RINTSTS, 0xffff_ffff);
        h.write(CMD, 1 << 31 | 1 << 6 | 8);           // CMD8 with a short response
        assert_eq!(h.read(RINTSTS), INT_CMD_DONE | INT_RESP_TIMEOUT);
        assert_eq!(h.irq_sources(), 1);
        h.write(RINTSTS, 0xffff_ffff);
        assert_eq!(h.irq_sources(), 0);
        assert_eq!(h.commands(), 2);
    }
}
