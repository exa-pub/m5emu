//! The computer on the other end of the USB cable enumerates whatever the firmware's device
//! controller answers: device and configuration descriptors with any lengths, interfaces and
//! endpoints of any class (CDC-ACM, the video class), class requests that stall or answer
//! anything. None of it may panic or hang the host. `M5EMU_USBFUZZ_DEVICES` sets how many
//! random devices are enumerated (default 300).
use esp_periph::usb::{Handshake, UsbPort};
use esp_soc::usb_host::UsbHost;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: u64) -> u64 { self.next() % n.max(1) }
    fn bytes(&mut self, n: usize) -> Vec<u8> { (0..n).map(|_| self.next() as u8).collect() }
}

/// A configuration descriptor of random interfaces (CDC, the video class, anything) with
/// random endpoints and class-specific descriptors, its lengths sometimes wrong.
fn config(r: &mut Rng) -> Vec<u8> {
    let mut d = vec![9, 2, 0, 0, 0, 1, 0, 0x80, 50];
    for _ in 0..r.below(6) {
        let class = [2u8, 10, 14, 0xff, 3, r.next() as u8][r.below(6) as usize];
        d.extend_from_slice(&[9, 4, r.below(4) as u8, r.below(3) as u8, r.below(4) as u8, class, r.below(4) as u8, r.below(3) as u8, 0]);
        for _ in 0..r.below(4) {
            let len = [3u8, 5, 9, 13, 26, 0, 1, r.next() as u8][r.below(8) as usize];
            let mut c = vec![len, 0x24, r.below(16) as u8];
            c.extend(r.bytes(len.saturating_sub(3) as usize));
            d.extend(c);
        }
        for _ in 0..r.below(4) {
            d.extend_from_slice(&[7, 5, r.next() as u8, r.below(4) as u8, r.next() as u8, r.below(4) as u8, r.below(16) as u8]);
        }
    }
    if r.below(4) == 0 { let n = r.below(40) as usize; d.extend(r.bytes(n)); }
    let total = if r.below(5) == 0 { r.next() as u16 } else { d.len() as u16 };
    d[2..4].copy_from_slice(&total.to_le_bytes());
    if r.below(5) == 0 { let n = r.below(d.len() as u64 + 1) as usize; d.truncate(n); }
    d
}

/// A device whose control and data answers are random or shaped like descriptors.
struct Device { r: Rng, attached: bool, pending: Vec<u8>, config: Vec<u8> }
impl UsbPort for Device {
    fn attached(&self) -> bool { self.attached }
    fn reset_begin(&mut self) {}
    fn reset_end(&mut self) {}
    fn sof(&mut self, _frame: u16) {}
    fn idle(&mut self) {}
    fn setup(&mut self, _addr: u8, packet: [u8; 8]) -> Handshake {
        if self.r.below(200) == 0 { return [Handshake::Stall, Handshake::Nak][self.r.below(2) as usize]; }
        let (kind, length) = (packet[3], u16::from_le_bytes([packet[6], packet[7]]) as usize);
        let mps = [8u8, 16, 32, 64, 0, 7][self.r.below(6) as usize];
        self.pending = match (packet[1], kind) {
            (6, 1) => { let mut d = vec![18, 1, 0, 2, 0xef, 2, 1, mps]; d.extend(self.r.bytes(10)); d[17] = 1; d }
            (6, 2) => self.config.clone(),
            (6, 3) => { let n = self.r.below(40) as usize; let mut d = vec![n as u8, 3]; d.extend(self.r.bytes(n.saturating_sub(2))); d }
            _ => { let n = self.r.below(40) as usize; self.r.bytes(n) }
        };
        if self.r.below(8) != 0 { self.pending.truncate(length); }
        Handshake::Ack
    }
    fn out(&mut self, _addr: u8, _ep: u8, _data: &[u8]) -> Handshake { match self.r.below(200) { 0..=9 => Handshake::Nak, 10 => Handshake::Stall, _ => Handshake::Ack } }
    fn input(&mut self, _addr: u8, ep: u8) -> Result<Vec<u8>, Handshake> {
        match self.r.below(200) {
            0..=9 => return Err(Handshake::Nak),
            10 => return Err(Handshake::Stall),
            _ => {}
        }
        if ep == 0 {
            let n = self.pending.len().min(64);
            Ok(self.pending.drain(..n).collect())
        } else {
            // a video payload: a header of random length and flags, then data
            let n = self.r.below(1100) as usize;
            let mut p = self.r.bytes(n);
            let first = self.r.below(16) as u8;
            if let Some(h) = p.first_mut() { *h = first; }
            Ok(p)
        }
    }
}

#[test]
fn the_usb_host_takes_any_device() {
    let devices = std::env::var("M5EMU_USBFUZZ_DEVICES").ok().and_then(|v| v.parse().ok()).unwrap_or(300u64);
    let mut configured = 0;
    for seed in 0..devices {
        let mut r = Rng(seed);
        let config = config(&mut r);
        let mut d = Device { r, attached: true, pending: Vec::new(), config };
        let mut h = UsbHost::new();
        for frame in 0..3_000u32 {
            if frame % 997 == 996 && d.r.below(3) == 0 { d.attached = !d.attached; }
            h.frame(&mut d);
            if frame % 50 == 0 { h.serial_write(b"x"); let _ = h.serial_take(); }
        }
        if h.report().contains("configured") { configured += 1; }
    }
    // the random devices must also get through enumeration, or the class drivers go untested
    assert!(configured * 10 >= devices, "{configured} of {devices} devices configured");
}
