//! The host side of semihosting, as a debugger serves it (OpenOCD, probe-rs, QEMU's
//! `-semihosting`): the guest asks by a breakpoint, `Core::semihosting_request` recognises it, and
//! the answer comes from here. The calls are ARM's
//! (https://github.com/ARM-software/abi-aa/blob/2024Q3/semihosting/semihosting.rst), which the
//! Espressif chips share: https://docs.espressif.com/projects/esp-idf/en/v5.5/esp32s3/api-guides/semihosting.html
//!
//! The guest gets a command line, its own output streams, and an exit; the host's files stay
//! closed to it.
use emu_core::{Bus, Fault};

#[derive(Default)]
pub struct Semihost {
    /// what SYS_GET_CMDLINE answers
    pub cmdline: String,
}

/// What the guest's call leads to.
pub enum Answer { Return(u32), Exit(i32) }

const FAILED: u32 = u32::MAX;
/// The handles `:tt` opens to: reading, writing and appending.
const STDIN: u32 = 1;
const STDOUT: u32 = 2;
const STDERR: u32 = 3;
/// `ADP_Stopped_ApplicationExit`, the reason of an exit without an error
const APPLICATION_EXIT: u32 = 0x2_0026;

fn bytes<B: Bus>(bus: &mut B, at: u32, len: u32) -> Result<Vec<u8>, Fault> { (0..len).map(|i| bus.read8_unpriced(at.wrapping_add(i))).collect() }

impl Semihost {
    pub fn call<B: Bus>(&mut self, bus: &mut B, op: u32, param: u32) -> Answer {
        self.serve(bus, op, param).unwrap_or(Answer::Return(FAILED))
    }

    fn serve<B: Bus>(&mut self, bus: &mut B, op: u32, param: u32) -> Result<Answer, Fault> {
        let field = |bus: &mut B, i: u32| bus.read32_unpriced(param.wrapping_add(4 * i));
        Ok(Answer::Return(match op {
            // SYS_OPEN: the console only, `:tt`, by its fopen mode (r, w or a, four of each)
            0x01 => {
                let (name, mode, len) = (field(bus, 0)?, field(bus, 1)?, field(bus, 2)?);
                match mode / 4 {
                    _ if len != 3 || bytes(bus, name, 3)? != b":tt" => FAILED,
                    0 => STDIN,
                    1 => STDOUT,
                    2 => STDERR,
                    _ => FAILED,
                }
            }
            // SYS_CLOSE
            0x02 => 0,
            // SYS_WRITEC, SYS_WRITE0
            0x03 => { let c = bus.read8_unpriced(param)?; self.print(&[c]); 0 }
            0x04 => {
                let mut text = Vec::new();
                while let c @ 1.. = bus.read8_unpriced(param.wrapping_add(text.len() as u32))? { text.push(c); }
                self.print(&text);
                0
            }
            // SYS_WRITE: how many bytes were not written
            0x05 => {
                let (handle, at, len) = (field(bus, 0)?, field(bus, 1)?, field(bus, 2)?);
                if matches!(handle, STDOUT | STDERR) { let text = bytes(bus, at, len)?; self.print(&text); 0 } else { len }
            }
            // SYS_READ: how many bytes were not read; the console has nothing to read
            0x06 => field(bus, 2)?,
            // SYS_ISTTY
            0x09 => u32::from(matches!(field(bus, 0)?, STDIN..=STDERR)),
            // SYS_ERRNO
            0x13 => 0,
            // SYS_GET_CMDLINE: into the buffer, with a NUL that the length leaves out
            0x15 => {
                let (at, size) = (field(bus, 0)?, field(bus, 1)?);
                let line = self.cmdline.as_bytes();
                if line.len() as u32 >= size { return Ok(Answer::Return(FAILED)); }
                for (i, &b) in line.iter().chain(&[0]).enumerate() { bus.write8_unpriced(at.wrapping_add(i as u32), b)?; }
                bus.write32_unpriced(param.wrapping_add(4), line.len() as u32)?;
                0
            }
            // SYS_EXIT with the reason, SYS_EXIT_EXTENDED with the reason and the status
            0x18 => return Ok(Answer::Exit(i32::from(param != APPLICATION_EXIT))),
            0x20 => {
                let (reason, status) = (field(bus, 0)?, field(bus, 1)?);
                return Ok(Answer::Exit(if reason == APPLICATION_EXIT { status as i32 } else { 1 }));
            }
            _ => FAILED,
        }))
    }

    /// What the guest prints goes to the emulator's log: its consoles keep stdout to themselves.
    fn print(&self, text: &[u8]) {
        use std::io::Write as _;
        let _ = std::io::stderr().write_all(text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use emu_core::FlatRam;

    fn ram(words: &[u32], text: &[u8]) -> FlatRam {
        let mut ram = FlatRam::new(0x1000, 256);
        for (i, w) in words.iter().enumerate() { ram.mem[4 * i..4 * i + 4].copy_from_slice(&w.to_le_bytes()); }
        ram.mem[64..64 + text.len()].copy_from_slice(text);
        ram
    }
    fn returned(a: Answer) -> u32 { match a { Answer::Return(v) => v, Answer::Exit(n) => panic!("exit {n}") } }

    #[test]
    fn the_command_line_comes_with_its_length_or_not_at_all() {
        let mut host = Semihost { cmdline: "run_addr 7".into() };
        let mut bus = ram(&[0x1040, 11], b"");
        assert_eq!(returned(host.call(&mut bus, 0x15, 0x1000)), 0);
        assert_eq!((&bus.mem[64..75], bus.mem[4]), (&b"run_addr 7\0"[..], 10));
        let mut small = ram(&[0x1040, 10], b"");
        assert_eq!(returned(host.call(&mut small, 0x15, 0x1000)), FAILED, "no room for the NUL");
    }

    #[test]
    fn only_the_console_opens() {
        let mut host = Semihost::default();
        assert_eq!(returned(host.call(&mut ram(&[0x1040, 8, 3], b":tt"), 0x01, 0x1000)), STDERR);
        assert_eq!(returned(host.call(&mut ram(&[0x1040, 0, 3], b"a.c"), 0x01, 0x1000)), FAILED);
        assert_eq!(returned(host.call(&mut ram(&[STDIN, 0x1040, 3], b"abc"), 0x05, 0x1000)), 3, "stdin takes nothing");
    }

    #[test]
    fn an_exit_carries_its_status() {
        let mut host = Semihost::default();
        let mut exit = |op, param, words: &[u32]| match host.call(&mut ram(words, b""), op, param) { Answer::Exit(n) => n, Answer::Return(v) => panic!("{v}") };
        assert_eq!((exit(0x18, 0x20026, &[]), exit(0x18, 0x20023, &[])), (0, 1));
        assert_eq!((exit(0x20, 0x1000, &[0x20026, 101]), exit(0x20, 0x1000, &[0x20023, 0])), (101, 1));
    }
}
