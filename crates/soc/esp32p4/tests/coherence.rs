//! Caches are not modelled as storage (emu-core README, "Known discrepancies"; docs/risks.md R17):
//! a store through the cache reaches memory at once, so a DMA engine, which reads memory and not
//! the cache, sees it without the write-back ESP-IDF's `esp_cache_msync(..., C2M)` performs on
//! silicon, and the CPU sees what a DMA engine wrote without the invalidation (M2C). This test pins
//! that behaviour down, so that a cache model that changes it has to say so.
use esp32p4::bus::{SocBus, PSRAM_LOW, PSRAM_VALID, UNCACHED};
use riscv_rv32::bus::Bus;

fn bus_with_psram_page() -> SocBus {
    let mut b = SocBus::new(1 << 20, 1 << 20, [0x24, 0x0a, 0xc4, 0, 0, 1], (1, 0));
    // SPI_MEM_S_MMU_ITEM_INDEX = 0, SPI_MEM_S_MMU_ITEM_CONTENT = PSRAM page 0: 0x4800_0000 maps it
    b.write32(0x5008_E380, 0).unwrap();
    b.write32(0x5008_E37C, PSRAM_VALID).unwrap();
    b
}

#[test]
fn a_cached_store_reaches_psram_without_a_write_back() {
    let mut b = bus_with_psram_page();
    b.write32(PSRAM_LOW + 0x40, 0x1234_5678).unwrap();
    // what a DMA engine fetches: the memory itself, here through the non-cacheable alias
    assert_eq!(b.psram[0x40..0x44], 0x1234_5678u32.to_le_bytes(), "the store is in PSRAM at once");
    assert_eq!(b.read32(PSRAM_LOW + UNCACHED + 0x40).unwrap(), 0x1234_5678);
}

#[test]
fn memory_a_dma_engine_wrote_is_read_without_an_invalidation() {
    let mut b = bus_with_psram_page();
    assert_eq!(b.read32(PSRAM_LOW + 0x80).unwrap(), 0, "the line is read (and on silicon cached)");
    b.psram[0x80..0x84].copy_from_slice(&0xdead_beefu32.to_le_bytes());   // a DMA engine's write
    assert_eq!(b.read32(PSRAM_LOW + 0x80).unwrap(), 0xdead_beef, "no stale line");
}
