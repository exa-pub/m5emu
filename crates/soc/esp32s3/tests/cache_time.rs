use emu_core::Bus;
use esp32s3::bus::{MMU_SPIRAM, MMU_TABLE};

/// A core that misses the DCache on every load stalls, and the stall is time for the whole
/// machine: CCOUNT and the bus clock move together.
#[test]
fn psram_misses_cost_time_on_the_core_and_on_the_bus_alike() {
    for second in [None, Some(&[0x06u8, 0xff, 0xff][..]), Some(&[0x00, 0x70, 0x00, 0x06, 0xff, 0xff][..])] { run(second); }
}

fn run(second: Option<&[u8]>) {
    let mut m = esp32s3::machine_at_240([1; 6]);
    if let Some(prog) = second {
        esp_soc::SocBus::load_bytes(&mut m.bus, 0x4000_0400, prog).unwrap();
        m.bus.write32(0x600c_0000, 0b010).unwrap();
    }
    m.set_approximate_jit_timing(1, 64).unwrap();
    m.bus.enable_cache_model();
    for core in &mut m.cores { core.price_control = true; }
    // l32i a3, a2, 0 ; addi a2, a2, 32 ; j .-6
    esp_soc::SocBus::load_bytes(&mut m.bus, 0x4037_0000, &[0x32, 0x22, 0x00, 0x22, 0xc2, 0x20, 0x86, 0xfd, 0xff]).unwrap();
    m.bus.write32(MMU_TABLE, MMU_SPIRAM).unwrap();
    m.cores[0].pc = 0x4037_0000;
    m.cores[0].ps = 0;
    m.cores[0].set_ar(2, 0x3c00_0000);
    m.max_cycles = 2_000_000;
    m.run(u64::MAX);
    let model = m.bus.cache_model.as_ref().unwrap();
    assert!(model.psram_misses > 100, "{model:?}");
    let (ccount, bus) = (m.cores[0].ccount as u64, m.bus.cycles);
    eprintln!("ccount {ccount} / {} bus {bus} misses {} insns {}", m.cores[1].ccount, model.psram_misses, m.insns());
    assert!(ccount.abs_diff(bus) < bus / 50, "ccount {ccount} bus {bus}");
    if second.is_some() { assert!((m.cores[1].ccount as u64).abs_diff(bus) < bus / 50, "core 1 ccount {} bus {bus}", m.cores[1].ccount); }
}

/// What firmware writes to EXTMEM and SPI0 reshapes the caches and reprices their misses.
#[test]
fn the_caches_follow_the_registers() {
    let mut m = esp32s3::machine_at_240([1; 6]);
    m.bus.enable_cache_model();
    let config = |m: &esp32s3::Machine| m.bus.cache_model.as_ref().unwrap().config;
    assert_eq!(config(&m).icache, esp32s3::cache::Geometry { bytes: 16 << 10, ways: 4, line: 16 });
    m.bus.write32(0x600c_4060, 0b1110).unwrap();                   // ICACHE_CTRL: 32 KiB, 8 ways, 32-byte lines
    m.bus.write32(0x600c_4000, (2 << 3) | (1 << 2)).unwrap();      // DCACHE_CTRL: 64 KiB, 64-byte lines
    assert_eq!(config(&m).icache, esp32s3::cache::Geometry { bytes: 32 << 10, ways: 8, line: 32 });
    assert_eq!(m.bus.approximate_cache_stats().map(|_| ()), Some(()));
    let slow = config(&m).prices.flash_fill;
    m.bus.write32(0x6000_3014, 1 << 31).unwrap();                  // SPI_MEM_CLOCK: the core clock undivided
    assert!(config(&m).prices.flash_fill < slow);
    esp_soc::SocBus::reboot(&mut m.bus, [1; 6]);
    assert_eq!(config(&m).icache.bytes, 16 << 10, "a reset puts the cache controller back");
}
