//! The guests' consoles on the one stdout of the process: the main chip's USB and UARTs, and the
//! co-processor's UART0, each line whole. A stream's line is printed when it ends; the start of one
//! whose stream falls quiet is printed too, so that a prompt is seen, and is then the open line.
//! The other streams keep their lines until it ends, or until its own stream has been silent for
//! `YIELD_MS` more: a prompt nobody answers must not hold them for ever.
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};

/// How long a console stays silent before the start of a line it wrote is printed, in emulated
/// milliseconds: far more than between two bytes at any baud a console uses, or a scheduler tick.
const QUIET_MS: u64 = 50;
/// How long after that an open line others wait for is ended for them.
const YIELD_MS: u64 = 1000;
/// Text a stream keeps back, at most: beyond it what there is of the line is printed.
const LINE_MAX: usize = 4096;
/// Text a stream keeps back for another's open line, at most.
const WAIT_MAX: usize = 1 << 16;

/// The open line of the process's stdout.
pub(super) static STDOUT: OpenLine = OpenLine::new();

pub(super) struct OpenLine {
    /// the stream whose unfinished line is the last thing printed, plus one; 0: none is
    owner: AtomicUsize,
    /// another stream has lines to print and waits for it
    waiting: AtomicBool,
}

impl OpenLine {
    pub const fn new() -> Self { OpenLine { owner: AtomicUsize::new(0), waiting: AtomicBool::new(false) } }

    /// What `stream` prints now of its `pending` text, silent for `quiet_ms`. With a `tag` its
    /// lines carry it and are never left open; without one the stream is of the main chip, which
    /// `stream` numbers. `end`: the run is over, nothing is kept.
    pub fn take(&self, stream: usize, tag: Option<&str>, pending: &mut Vec<u8>, quiet_ms: u64, end: bool) -> Vec<u8> {
        let open = self.owner.load(Relaxed);
        let mine = tag.is_none() && open == stream + 1;
        if pending.is_empty() {
            if !(mine && quiet_ms >= QUIET_MS + YIELD_MS && self.waiting.swap(false, Relaxed)) { return Vec::new(); }
            self.owner.store(0, Relaxed);
            return b"\n".to_vec();
        }
        let all = end || quiet_ms >= QUIET_MS || pending.len() > LINE_MAX;
        let cut = if all { pending.len() } else { pending.iter().rposition(|&b| b == b'\n').map_or(0, |p| p + 1) };
        if cut == 0 { return Vec::new(); }
        let mut out = Vec::new();
        if open != 0 && !mine {
            if !end && pending.len() <= WAIT_MAX { self.waiting.store(true, Relaxed); return Vec::new(); }
            out.push(b'\n');
        }
        let text: Vec<u8> = pending.drain(..cut).collect();
        let ended = text.ends_with(b"\n");
        match tag {
            Some(tag) => {
                for line in text.split_inclusive(|&b| b == b'\n') { out.extend_from_slice(tag.as_bytes()); out.extend_from_slice(line); }
                if !ended { out.push(b'\n'); }
            }
            None => out.extend_from_slice(&text),
        }
        self.owner.store(if ended || tag.is_some() { 0 } else { stream + 1 }, Relaxed);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Main chip (stream 1) and co-processor on one stdout: what each has to say, how long it has
    /// been silent, and all that was printed.
    struct Two { line: OpenLine, main: Vec<u8>, co: Vec<u8>, out: String }
    impl Two {
        fn new() -> Self { Two { line: OpenLine::new(), main: vec![], co: vec![], out: String::new() } }
        fn main(&mut self, text: &str, quiet: u64) { self.main.extend(text.bytes()); let o = self.line.take(1, None, &mut self.main, quiet, false); self.out += std::str::from_utf8(&o).unwrap(); }
        fn co(&mut self, text: &str, quiet: u64) { self.co.extend(text.bytes()); let o = self.line.take(1, Some("[co] "), &mut self.co, quiet, false); self.out += std::str::from_utf8(&o).unwrap(); }
    }

    #[test]
    fn a_co_processor_s_line_waits_for_the_main_chip_s_to_end() {
        let mut t = Two::new();
        t.main("waiting for the slave ", 0);
        t.main("", 60);
        assert_eq!(t.out, "waiting for the slave ", "a line that stalls is shown");
        t.co("ready\n", 0);
        t.main("... up\n", 0);
        t.co("", 5);
        assert_eq!(t.out, "waiting for the slave ... up\n[co] ready\n");
    }

    #[test]
    fn a_prompt_does_not_hold_the_others_for_ever() {
        let mut t = Two::new();
        t.main("esp> ", 60);
        t.co("one\ntwo\n", 0);
        t.main("", 900);
        assert_eq!(t.out, "esp> ");
        t.main("", 1100);
        t.co("", 1000);
        assert_eq!(t.out, "esp> \n[co] one\n[co] two\n");
        t.main("", 2000);
        assert_eq!(t.out, "esp> \n[co] one\n[co] two\n", "nobody waits: nothing more");
    }

    #[test]
    fn a_tagged_line_that_stalls_is_ended_and_the_end_of_the_run_keeps_nothing() {
        let mut t = Two::new();
        t.co("half", 60);
        t.main("a line\n", 0);
        t.co(" more\n", 0);
        assert_eq!(t.out, "[co] half\na line\n[co]  more\n");
        t.main("prompt", 60);
        t.co.extend(b"last");
        let rest = t.line.take(1, Some("[co] "), &mut t.co, 0, true);
        assert_eq!(rest, b"\n[co] last\n");
    }
}
