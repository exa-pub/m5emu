//! The C3's link controller is the shared model in `esp_soc::ble::lc`; it joins the device set
//! at the firmware's first access to it (or `enable_ble_full`), gated by the SYSCON and RTC
//! power registers.
#[derive(emu_snap::Snap)]
pub struct C3;
impl esp_soc::ble::lc::Layout for C3 {
    const CPU_HZ: u64 = crate::periph::CPU_HZ;
    const DRAM_LOW: u32 = crate::bus::DRAM_LOW;
    const DRAM_IN_SRAM: usize = crate::bus::DRAM_IN_SRAM;
}
pub type BleLc = esp_soc::ble::lc::BleLc<C3>;

#[cfg(test)]
mod tests {
    use super::*;
    use esp_periph::Device;
    use esp_soc::ble::lc::{REQUEST, TIMER};
    const HALF_US_CYCLES: u64 = BleLc::HALF_US_CYCLES;

    #[test]
    fn gated_writes_are_ignored_and_bt_reset_cancels_work() {
        let mut p = crate::periph::Peripherals::new([0; 6]);
        p.enable_ble_full(false);
        p.write32(0x6003108c, 12);
        p.write32(0x60026014, 0xffff_ffdf);
        assert_eq!(p.read32(0x6003108c), 0);
        for bit in [3, 9, 10, 11, 12, 13] {
            p.write32(0x6003108c, 34);
            p.write32(0x6003101c, REQUEST);
            p.write32(0x600310ec, 100);
            p.write32(0x600310f0, 624);
            p.write32(0x60026018, 1 << bit);
            p.write32(0x6003108c, 56);
            p.write32(0x60026018, 0);
            assert_eq!(p.read32(0x6003108c), 0);
            assert_eq!(p.ble_lc.next_deadline(), None);
            assert_eq!(p.read32(0x60031014), 0);
        }
    }

    #[test]
    fn disabled_observer_does_not_format_or_queue_and_reboot_keeps_loss_count() {
        let mut d = BleLc::default(); d.enable();
        assert!(d.take_observation().is_none());
        d.observe(true);
        d.push_observation("queued".into(), 7);
        let mut m = crate::machine([0; 6], 4 << 20);
        m.bus.periph.ble_lc = d;
        m.reboot();
        assert!(m.bus.periph.work_pending);
        assert_eq!(m.bus.periph.misc.active_optional, [0x31]);
        assert_eq!(m.bus.periph.ble_lc.take_observation().as_deref(), Some("[ble-observer] dropped=7"));
        assert_eq!(m.bus.periph.ble_lc.take_observation().as_deref(), Some("queued"));
    }

    #[test]
    fn silicon_readbacks_follow_configuration_and_power_state() {
        let mut p = crate::periph::Peripherals::new([0; 6]);
        p.enable_ble_full(false);
        assert_eq!(p.read32(0x60026014), 0xfffc_e030);
        assert_eq!(p.read32(0x600c0024), 0x0200_1001);
        assert_eq!(p.read32(0x60031004), 0);
        p.write32(0x60026014, 0xffff_ffdf);
        assert_eq!(p.read32(0x60031004), 0x0900_1b00);
        for (addr, mask) in [(0x60026014, 1 << 16), (0x60026018, 1 << 11),
            (0x60008088, 1 << 11), (0x6000808c, 1 << 22)] {
            let before = p.read32(addr);
            p.write32(addr, before ^ mask);
            assert_eq!(p.read32(0x60031004), 0);
            p.write32(addr, before);
            assert_eq!(p.read32(0x60031004), 0x0900_1b00);
        }
        assert_eq!(p.read32(0x60031008), 0x0f22_d0b0);
        assert_eq!(p.read32(0x6003107c), 0xe400_e400);
        let config = p.read32(0x60031048);
        p.write32(0x60031048, config | 0x1f0);
        assert_eq!(p.read32(0x60031048), 0x0003_fff7);
        p.write32(0x60031070, 0);
        assert_eq!(p.read32(0x60031070), 2);
        p.write32(0x6003108c, 0x0064_0064);
        assert_eq!(p.read32(0x6003108c), 100);
        for (value, expected) in [(0x331, 0x331), (0x221, 0x1221), (0x1220, 0x220)] {
            p.write32(0x600310f8, value);
            assert_eq!(p.read32(0x600310f8), expected);
        }
    }

    #[test]
    fn optional_device_routes_source_eight_only_when_enabled() {
        let mut p = crate::periph::Peripherals::new([0; 6]);
        assert_eq!(p.ble_lc.clock(), None);
        assert!(!p.ble_lc.has_deadline());
        assert!(p.misc.active_optional.is_empty());
        // the firmware's first access enables the core; while BT is powered down and isolated it
        // ignores writes and reads 0
        p.write32(0x6003101c, REQUEST);
        p.tick(1000);
        assert!(p.ble_lc.enabled());
        assert_eq!(p.read32(0x6003101c), 0);
        p.enable_ble_full(false);
        assert!(p.work_pending);
        assert_eq!(p.misc.active_optional, [0x31]);
        p.write32(0x60026014, 0xffff_ffdf);
        p.write32(0x600c2020, 9);
        p.write32(0x6003100c, TIMER);
        p.write32(0x600310ec, 1);
        p.write32(0x600310f0, 624);
        p.tick(625 * HALF_US_CYCLES);
        p.refresh_lines();
        assert_eq!(p.source_status()[0] & (1 << 8), 1 << 8);
        assert_ne!(p.intc.lines.level & (1 << 9), 0);
        p.write32(0x60031018, TIMER);
        p.write32(0x600312d8, 1);
        p.refresh_lines();
        assert_eq!(p.intc.lines.level & (1 << 9), 0);
    }
}
