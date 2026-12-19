//! The phone's GATT client (`ble::peer::AirHost`) reads what the firmware's GATT server
//! answers through the world's central: ATT responses and notifications of any opcode and
//! length, advertising data of any shape, links that end at any time. None of it may panic.
//! `M5EMU_BLEFUZZ_RUNS` sets the number of random sessions (default 40).
use esp_soc::ble::peer::{advertising_fields, AirHost};
use world::ble::link::HostEvent;
use world::ble::{BleAir, Heard};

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

/// A world whose central reports random events to the host: answers shaped like ATT (an
/// opcode the client waits for, random handles and lengths) or anything.
struct Air(Rng);
impl BleAir for Air {
    fn ble_heard(&mut self, _: u8, _: u64, _: u64) -> Vec<Heard> { Vec::new() }
    fn ble_scan_request(&mut self, _: usize, _: u8, _: u64) -> Option<Heard> { None }
    fn ble_device_tx(&mut self, _: u8, _: &[u8], _: u64) {}
    fn ble_host_poll(&mut self, _: u64) -> Option<HostEvent> {
        let r = &mut self.0;
        Some(match r.below(12) {
            0 => return None,
            1 => { let n = r.below(40) as usize; HostEvent::Advertising(r.bytes(n)) }
            2 => HostEvent::Connected,
            3 if r.below(4) == 0 => HostEvent::Disconnected(r.next() as u8),
            _ => {
                let op = [0x01u8, 0x03, 0x05, 0x09, 0x0b, 0x0d, 0x11, 0x13, 0x1b, 0x1d, 0x52, r.next() as u8][r.below(12) as usize];
                let n = r.below(30) as usize;
                let mut p = vec![op];
                p.extend(r.bytes(n));
                if op == 0x09 || op == 0x11 { if let Some(l) = p.get_mut(1) { *l = [2u8, 4, 6, 7, 20, 0, 1][r.below(7) as usize]; } }
                HostEvent::L2cap([4u16, 4, 4, 5, 6, r.next() as u16][r.below(6) as usize], p)
            }
        })
    }
}

#[test]
fn the_gatt_client_takes_any_answer() {
    let runs = std::env::var("M5EMU_BLEFUZZ_RUNS").ok().and_then(|v| v.parse().ok()).unwrap_or(40u64);
    for seed in 0..runs {
        let mut air = Air(Rng(seed));
        let mut host = AirHost::default();
        for c in ["connect", "discover", "read 3", "write 0x10 0102", "subscribe 7", "discover"] { host.command(c).unwrap(); }
        for t in 0..100 { host.pump(&mut air, t * 1_000); }
        let _ = host.drain_log();
    }
    let mut r = Rng(7);
    for _ in 0..2_000 { let n = r.below(64) as usize; let _ = advertising_fields(&r.bytes(n)); }
}
