//! An independent oracle for the CPU crates' differential tests: Espressif's QEMU, driven through
//! its GDB remote serial protocol (feature `oracle`, used only by `#[ignore]`d tests).
//!
//! `M5EMU_QEMU` names a directory with launchers `qemu-system-xtensa` and `qemu-system-riscv32`;
//! `scripts/qemu-oracle.sh` fetches the pinned release and writes them (running QEMU in a container
//! when the host lacks its libraries). Each instance listens on its own local port and is held at
//! reset (`-S`) until the test writes state and single-steps it.
use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// A GDB remote-protocol connection (no-ack mode once connected).
pub struct Rsp {
    stream: TcpStream,
    buf: Vec<u8>,
    noack: bool,
}

fn hex(bytes: &[u8]) -> String { bytes.iter().map(|b| format!("{b:02x}")).collect() }

/// Bytes from a hex string (`None` when it is not one).
pub fn unhex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) { return None; }
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok()).collect()
}

impl Rsp {
    /// Connect to `127.0.0.1:port`, retrying until `wait` has passed (QEMU may still be starting).
    pub fn connect(port: u16, wait: Duration) -> io::Result<Rsp> {
        let start = Instant::now();
        let stream = loop {
            match TcpStream::connect(("127.0.0.1", port)) {
                Ok(s) => break s,
                Err(e) if start.elapsed() > wait => return Err(e),
                Err(_) => std::thread::sleep(Duration::from_millis(50)),
            }
        };
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(Duration::from_secs(20)))?;
        let mut rsp = Rsp { stream, buf: Vec::new(), noack: false };
        let r = rsp.cmd("QStartNoAckMode")?;
        rsp.noack = r == "OK";
        Ok(rsp)
    }

    /// Wait at most `t` for each answer from now on.
    pub fn set_timeout(&mut self, t: Duration) -> io::Result<()> { self.stream.set_read_timeout(Some(t)) }

    pub fn send(&mut self, payload: &str) -> io::Result<()> {
        let sum = payload.bytes().fold(0u8, |a, b| a.wrapping_add(b));
        self.stream.write_all(format!("${payload}#{sum:02x}").as_bytes())
    }

    pub fn recv(&mut self) -> io::Result<String> {
        loop {
            if let Some(i) = self.buf.iter().position(|&b| b == b'$') {
                if let Some(j) = self.buf[i..].iter().position(|&b| b == b'#').map(|j| i + j) {
                    if self.buf.len() >= j + 3 {
                        let pkt = String::from_utf8_lossy(&self.buf[i + 1..j]).into_owned();
                        self.buf.drain(..j + 3);
                        if !self.noack { self.stream.write_all(b"+")?; }
                        return Ok(pkt);
                    }
                }
            }
            let mut chunk = [0u8; 65536];
            let n = self.stream.read(&mut chunk)?;
            if n == 0 { return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "QEMU closed the connection")); }
            self.buf.extend_from_slice(&chunk[..n]);
        }
    }

    pub fn cmd(&mut self, payload: &str) -> io::Result<String> {
        self.send(payload)?;
        self.recv()
    }

    fn ok(&mut self, payload: &str) -> io::Result<()> {
        let r = self.cmd(payload)?;
        if r == "OK" { Ok(()) } else { Err(io::Error::other(format!("{}: {r}", &payload[..payload.len().min(24)]))) }
    }

    /// The raw register block of `g`.
    pub fn read_all(&mut self) -> io::Result<Vec<u8>> {
        let r = self.cmd("g")?;
        unhex(&r).ok_or_else(|| io::Error::other(format!("g: {r}")))
    }

    pub fn write_all(&mut self, regs: &[u8]) -> io::Result<()> { let p = format!("G{}", hex(regs)); self.ok(&p) }

    /// Register `n` as a little-endian word, `None` when the target refuses it.
    pub fn read_reg(&mut self, n: u32) -> io::Result<Option<u32>> {
        let r = self.cmd(&format!("p{n:x}"))?;
        Ok(unhex(&r).filter(|b| b.len() >= 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])))
    }

    pub fn write_reg(&mut self, n: u32, v: u32) -> io::Result<()> { let p = format!("P{n:x}={}", hex(&v.to_le_bytes())); self.ok(&p) }

    pub fn read_mem(&mut self, addr: u32, len: usize) -> io::Result<Vec<u8>> {
        let mut out = Vec::with_capacity(len);
        while out.len() < len {
            let n = (len - out.len()).min(0x700);
            let a = addr.wrapping_add(out.len() as u32);
            let r = self.cmd(&format!("m{a:x},{n:x}"))?;
            match unhex(&r) { Some(b) if b.len() == n => out.extend(b), _ => return Err(io::Error::other(format!("m{a:x},{n:x}: {r}"))) }
        }
        Ok(out)
    }

    pub fn write_mem(&mut self, addr: u32, data: &[u8]) -> io::Result<()> {
        for (k, chunk) in data.chunks(0x700).enumerate() {
            let a = addr.wrapping_add((k * 0x700) as u32);
            self.ok(&format!("M{a:x},{:x}:{}", chunk.len(), hex(chunk)))?;
        }
        Ok(())
    }

    /// Single-step the selected CPU; the stop reply.
    pub fn step(&mut self) -> io::Result<String> { self.cmd("s") }
}

/// One QEMU process (or the container running it) held at reset with its GDB stub listening.
pub struct Qemu {
    child: Child,
    pub rsp: Rsp,
}

impl Qemu {
    /// The launcher directory from `M5EMU_QEMU`, if set.
    pub fn dir() -> Option<String> { std::env::var("M5EMU_QEMU").ok().filter(|d| !d.is_empty()) }

    /// Start `$M5EMU_QEMU/<program>` with `args` plus the GDB stub on a free local port.
    pub fn launch(program: &str, args: &[&str]) -> io::Result<Qemu> {
        let dir = Self::dir().ok_or_else(|| io::Error::other("M5EMU_QEMU is not set (see scripts/qemu-oracle.sh)"))?;
        let port = TcpListener::bind(("127.0.0.1", 0))?.local_addr()?.port();
        let child = Command::new(format!("{dir}/{program}"))
            .args(args)
            .args(["-nographic", "-monitor", "none", "-serial", "none", "-S", "-gdb", &format!("tcp:127.0.0.1:{port}")])
            .env("M5EMU_QEMU_NAME", format!("m5emu-oracle-{}-{port}", std::process::id()))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .spawn()?;
        let rsp = Rsp::connect(port, Duration::from_secs(60))?;
        Ok(Qemu { child, rsp })
    }
}

impl Drop for Qemu {
    fn drop(&mut self) {
        let _ = self.rsp.send("k");
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(5) {
            if let Ok(Some(_)) = self.child.try_wait() { return; }
            std::thread::sleep(Duration::from_millis(20));
        }
        // the launcher forwards SIGTERM to the container it started
        let _ = Command::new("kill").args(["-TERM", &self.child.id().to_string()]).status();
        std::thread::sleep(Duration::from_millis(500));
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
