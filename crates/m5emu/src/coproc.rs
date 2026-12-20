//! A board's co-processor (an ESP32-C6 running ESP-Hosted's slave firmware on SDIO): built here
//! from the firmware given with `--coprocessor`, then handed to the main chip, which runs it in
//! turns (`esp_soc::coproc`). Its Wi-Fi is the one on the world's air.
use esp_periph::sdio_slave::{self, HostCard, SdioSlave};
use esp_periph::sdmmc::SdCard;
use esp_soc::coproc::{Coprocessor, CoprocessorWiring, MachineCoprocessor};
use esp_soc::{Machine, Soc, SocBus as _};

/// Where an app-only image goes, and the partition table written in front of it: ESP-Hosted's
/// `partitions_eh_cp_ota_4m.csv` for its co-processor examples (esp-hosted-mcu 2e3f6c8b,
/// `examples/wifi/sta/cp`, the project the Waveshare image names). A guess: a vendor image may
/// have been built with another table; the app only needs NVS, PHY data and its own partition.
const APP_OFFSET: usize = 0x1_0000;
const PARTITIONS: &[(&str, u8, u8, u32, u32)] = &[
    ("nvs", 1, 0x02, 0x9000, 0x4000),
    ("otadata", 1, 0x00, 0xd000, 0x2000),
    ("phy_init", 1, 0x01, 0xf000, 0x1000),
    ("ota_0", 0, 0x10, 0x10000, 0x1C0000),
    ("ota_1", 0, 0x11, 0x1D0000, 0x1C0000),
];

/// The binary partition table ESP-IDF's `gen_esp32part.py` writes: 32-byte entries (magic AA50h,
/// type, subtype, offset, size, label, flags), then the MD5 entry (EBEBh) over them.
pub fn partition_table(parts: &[(&str, u8, u8, u32, u32)]) -> Vec<u8> {
    let mut t = Vec::new();
    for &(label, ty, sub, off, size) in parts {
        t.extend_from_slice(&[0xaa, 0x50, ty, sub]);
        t.extend_from_slice(&off.to_le_bytes());
        t.extend_from_slice(&size.to_le_bytes());
        let mut l = [0u8; 16];
        l[..label.len()].copy_from_slice(label.as_bytes());
        t.extend_from_slice(&l);
        t.extend_from_slice(&0u32.to_le_bytes());
    }
    let digest = md5(&t);
    t.extend_from_slice(&[0xeb, 0xeb]);
    t.extend_from_slice(&[0xff; 14]);
    t.extend_from_slice(&digest);
    t.resize(0xc00, 0xff);
    t
}

/// MD5 (RFC 1321), for the partition table's checksum.
fn md5(data: &[u8]) -> [u8; 16] {
    const S: [u32; 64] = [7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20,
        4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21];
    let k: Vec<u32> = (0..64).map(|i| ((i as f64 + 1.0).sin().abs() * 4294967296.0) as u32).collect();
    let (mut a0, mut b0, mut c0, mut d0) = (0x67452301u32, 0xefcdab89u32, 0x98badcfeu32, 0x10325476u32);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 { msg.push(0); }
    msg.extend_from_slice(&((data.len() as u64) * 8).to_le_bytes());
    for chunk in msg.chunks(64) {
        let m: Vec<u32> = chunk.chunks(4).map(|w| u32::from_le_bytes(w.try_into().unwrap())).collect();
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i / 16 { 0 => ((b & c) | (!b & d), i), 1 => ((d & b) | (!d & c), (5 * i + 1) % 16), 2 => (b ^ c ^ d, (3 * i + 5) % 16), _ => (c ^ (b | !d), (7 * i) % 16) };
            let f = f.wrapping_add(a).wrapping_add(k[i]).wrapping_add(m[g]);
            a = d; d = c; c = b;
            b = b.wrapping_add(f.rotate_left(S[i]));
        }
        a0 = a0.wrapping_add(a); b0 = b0.wrapping_add(b); c0 = c0.wrapping_add(c); d0 = d0.wrapping_add(d);
    }
    let mut out = [0u8; 16];
    for (i, v) in [a0, b0, c0, d0].iter().enumerate() { out[4 * i..4 * i + 4].copy_from_slice(&v.to_le_bytes()); }
    out
}

/// Start the firmware as after a reset: from the ROM when a bootloader is in flash, else the app
/// entered directly (as the bootloader would).
fn enter<S: Soc>(m: &mut Machine<S>) {
    if m.bus.flash_image().get(S::BOOTLOADER_OFFSET) != Some(&0xe9) { let _ = m.boot_app(APP_OFFSET); }
}

/// The co-processor `wiring` names, running `firmware`, with its SDIO card for the main chip.
pub fn build(wiring: &CoprocessorWiring, firmware: &[u8], rom_option: Option<&str>, mac: [u8; 6], clock: &world::Clock,
             wifi: Option<(world::wifi::ApConfig, Option<world::net::nat::Nat>)>, jit: bool) -> Result<(Box<dyn Coprocessor>, Box<dyn SdCard + Send>), String> {
    let flash = (wiring.flash_mb as usize) << 20;
    // the SoCs that have the SDIO slave: their machine, then the same steps for each
    macro_rules! on {
        ($soc:ty, $m:expr) => {{
            let mut m = $m;
            for core in &mut m.cores { emu_core::Core::set_jit(core, jit); }
            m.bus.set_flash_size(flash);
            m.load_rom(&crate::find_rom(rom_option, <$soc as Soc>::ROM_ELF)?)?;
            // a merged image carries its partition table at 0x8000; an app image goes behind one
            if firmware.get(0x8000..0x8002) == Some(&[0xaa, 0x50]) {
                m.write_flash(0, firmware)?;
            } else {
                m.write_flash(0x8000, &partition_table(PARTITIONS))?;
                m.write_flash(APP_OFFSET, firmware)?;
            }
            let link = sdio_slave::link();
            m.bus.periph.sdio = SdioSlave::new(link.clone());
            if esp_soc::DebugFlags::from_env().has("sdio") { esp_periph::Device::debug(&mut m.bus.periph.sdio, true); }
            m.bus.set_world(clock);
            if let Some((cfg, nat)) = wifi { m.bus.attach_wifi(cfg, nat)?; }
            m.boot_rom();
            enter(&mut m);
            Ok((Box::new(MachineCoprocessor::new(m, enter::<$soc>)) as Box<dyn Coprocessor>, Box::new(HostCard::new(link)) as Box<dyn SdCard + Send>))
        }};
    }
    match wiring.soc {
        "esp32c6" => on!(esp32c6::C6, esp32c6::machine(mac, flash)),
        "esp32c5" => on!(esp32c5::C5, esp32c5::machine(mac, flash, 0)),
        other => Err(format!("no {other} co-processor yet (the SDIO slave is modelled on the C6 and C5)")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn md5_and_the_partition_table() {
        let hex = |d: [u8; 16]| d.iter().map(|b| format!("{b:02x}")).collect::<String>();
        assert_eq!(hex(md5(b"")), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(hex(md5(b"The quick brown fox jumps over the lazy dog")), "9e107d9d372bb6826bd81d3542a419d6");
        let t = partition_table(PARTITIONS);
        assert_eq!((&t[0..2], &t[160..162]), (&[0xaa, 0x50][..], &[0xeb, 0xeb][..]));
    }
}
