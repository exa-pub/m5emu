use esp_soc::SocBus;

#[test]
fn ledc_matrix_clock_reset_and_block_wiring() {
    let mut m = esp32s3::machine_at_240([0; 6]);
    let b = &mut m.bus;
    assert!(b.pwm_output(4).is_none());
    b.periph.write32(0x600c0018, 1 << 11);
    b.periph.write32(0x60004024, 1 << 4);
    b.periph.write32(0x600190d0, 3);
    b.periph.write32(0x600190a0, 8 | (256 << 4) | (1 << 25));
    b.periph.write32(0x60019008, 64 << 4);
    b.periph.write32(0x6001900c, 1 << 31);
    b.periph.write32(0x60019000, 4 | (1 << 4));
    b.periph.tick(10000);
    for (flags, duty) in [(0, 16384), (1 << 10, 16384), (1 << 9, 49151)] {
        b.periph.write32(0x60004564, 73 | flags);
        assert_eq!(b.pwm_output(4), Some((156250.0, duty)));
    }
    b.periph.write32(0x600c0018, 0);
    assert!(b.pwm_output(4).is_none());
    b.periph.write32(0x600c0018, 1 << 11);
    assert_eq!(b.pwm_output(4), Some((156250.0, 49151)));
    b.periph.write32(0x600c0020, 1 << 11);
    assert!(b.pwm_output(4).is_none());
    b.periph.write32(0x600c0020, 0);
    assert!(b.pwm_output(4).is_none());
}

#[test]
fn mcpwm_matrix_clock_reset_and_block_wiring() {
    for (base, signal, bit) in [(0x6001e000, 160, 17), (0x6002c000, 166, 20)] {
        let mut m = esp32s3::machine_at_240([0; 6]);
        let b = &mut m.bus;
        b.periph.write32(0x600c0018, 1 << bit);
        b.periph.write32(0x60004024, 1 << 4);
        for (off, value) in [(0, 15), (4, (19999 << 8) | 9), (8, 2 | (1 << 3)), (0x40, 1500), (0x50, 2 | (1 << 4))] {
            b.periph.write32(base + off, value);
        }
        for (flags, duty) in [(0, 4915), (1 << 10, 4915), (1 << 9, 60620)] {
            b.periph.write32(0x60004564, signal | flags);
            assert_eq!(b.pwm_output(4), Some((50.0, duty)));
        }
        b.periph.write32(0x600c0018, 0);
        assert!(b.pwm_output(4).is_none());
        b.periph.write32(0x600c0018, 1 << bit);
        assert_eq!(b.pwm_output(4), Some((50.0, 60620)));
        b.periph.write32(0x600c0020, 1 << bit);
        assert!(b.pwm_output(4).is_none());
        b.periph.write32(0x600c0020, 0);
        assert!(b.pwm_output(4).is_none());
    }
}

#[test]
fn ledc_clock_gate_resumes_interrupt_after_reboot() {
    let mut m = esp32s3::machine_at_240([0; 6]);
    for boot in 0..2 {
        if boot != 0 { m.reboot(); }
        let p = &mut m.bus.periph;
        let source = 35;
        let mask = 1 << (source % 32);
        assert_eq!(p.source_status()[source / 32] & mask, 0);
        p.write32(0x600c0018, 0x800);
        p.write32(0x600190d0, 0x3);
        p.write32(0x600190a0, 0x2001008);
        p.write32(0x600190c8, 0x1);
        p.tick(4096);
        assert_ne!(p.source_status()[source / 32] & mask, 0);
        p.write32(0x600190cc, 1);
        assert_eq!(p.source_status()[source / 32] & mask, 0);
        p.write32(0x600c0018, 0x0);
        p.tick(4096);
        assert_eq!(p.source_status()[source / 32] & mask, 0);
        p.write32(0x600c0018, 0x800);
        p.tick(4096);
        assert_ne!(p.source_status()[source / 32] & mask, 0, "clock gate must resume interrupts, boot {boot}");
        p.write32(0x600c0020, 0x800);
        assert_eq!(p.source_status()[source / 32] & mask, 0, "reset must clear cached interrupt");
        p.write32(0x600c0020, 0x0);
        p.tick(4096);
        assert_eq!(p.source_status()[source / 32] & mask, 0);
    }
}

#[test]
fn mcpwm0_clock_gate_resumes_interrupt_after_reboot() {
    let mut m = esp32s3::machine_at_240([0; 6]);
    for boot in 0..2 {
        if boot != 0 { m.reboot(); }
        let p = &mut m.bus.periph;
        let source = 31;
        let mask = 1 << (source % 32);
        assert_eq!(p.source_status()[source / 32] & mask, 0);
        p.write32(0x600c0018, 0x20000);
        p.write32(0x6001e004, 0x6300);
        p.write32(0x6001e008, 0xa);
        p.write32(0x6001e110, 0x8);
        p.tick(4096);
        assert_ne!(p.source_status()[source / 32] & mask, 0);
        p.write32(0x6001e11c, 8);
        assert_eq!(p.source_status()[source / 32] & mask, 0);
        p.write32(0x600c0018, 0x0);
        p.tick(4096);
        assert_eq!(p.source_status()[source / 32] & mask, 0);
        p.write32(0x600c0018, 0x20000);
        p.tick(4096);
        assert_ne!(p.source_status()[source / 32] & mask, 0, "clock gate must resume interrupts, boot {boot}");
        p.write32(0x600c0020, 0x20000);
        assert_eq!(p.source_status()[source / 32] & mask, 0, "reset must clear cached interrupt");
        p.write32(0x600c0020, 0x0);
        p.tick(4096);
        assert_eq!(p.source_status()[source / 32] & mask, 0);
    }
}

#[test]
fn mcpwm1_clock_gate_resumes_interrupt_after_reboot() {
    let mut m = esp32s3::machine_at_240([0; 6]);
    for boot in 0..2 {
        if boot != 0 { m.reboot(); }
        let p = &mut m.bus.periph;
        let source = 32;
        let mask = 1 << (source % 32);
        assert_eq!(p.source_status()[source / 32] & mask, 0);
        p.write32(0x600c0018, 0x100000);
        p.write32(0x6002c004, 0x6300);
        p.write32(0x6002c008, 0xa);
        p.write32(0x6002c110, 0x8);
        p.tick(4096);
        assert_ne!(p.source_status()[source / 32] & mask, 0);
        p.write32(0x6002c11c, 8);
        assert_eq!(p.source_status()[source / 32] & mask, 0);
        p.write32(0x600c0018, 0x0);
        p.tick(4096);
        assert_eq!(p.source_status()[source / 32] & mask, 0);
        p.write32(0x600c0018, 0x100000);
        p.tick(4096);
        assert_ne!(p.source_status()[source / 32] & mask, 0, "clock gate must resume interrupts, boot {boot}");
        p.write32(0x600c0020, 0x100000);
        assert_eq!(p.source_status()[source / 32] & mask, 0, "reset must clear cached interrupt");
        p.write32(0x600c0020, 0x0);
        p.tick(4096);
        assert_eq!(p.source_status()[source / 32] & mask, 0);
    }
}

/// A board that records what it is told about PWM.
#[derive(emu_snap::Snap)]
struct Heard(std::sync::Arc<std::sync::Mutex<Vec<(u8, Option<(f64, f64)>)>>>);
impl esp_soc::BoardModel for Heard {
    fn name(&self) -> &'static str { "heard" }
    fn pwm_changed(&mut self, pin: u8, signal: Option<(f64, f64)>) { self.0.lock().unwrap().push((pin, signal)); }
}

/// What firmware programs into the LEDC reaches the board once the duty latches at the timer's
/// overflow, through the same `pwm_changed` the classic ESP32 uses; a reset takes it away.
#[test]
fn ledc_signals_reach_the_board() {
    use emu_core::Bus;
    let heard = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut m = esp32s3::machine_at_240([0; 6]);
    m.bus.board = Box::new(Heard(heard.clone()));
    let b = &mut m.bus;
    for (addr, v) in [(0x600c0018, 1 << 11), (0x60004024, 1 << 4), (0x60004564, 73), (0x600190d0, 3), (0x600190a0, 8 | (256 << 4) | (1 << 25)),
                      (0x60019008, 64 << 4), (0x6001900c, 1 << 31), (0x60019000, 4 | (1 << 4))] {
        b.write32(addr, v).unwrap();
    }
    assert_eq!(heard.lock().unwrap().last(), Some(&(4, Some((156250.0, 0.0)))), "running, the duty not latched yet");
    esp_soc::SocBus::flush_ticks(b);
    b.tick(240_000);
    esp_soc::SocBus::flush_ticks(b);
    assert_eq!(heard.lock().unwrap().last(), Some(&(4, Some((156250.0, 16384.0 / 65535.0)))));
    b.write32(0x60004564, 73 | (1 << 9)).unwrap();                // inverted in the matrix
    assert_eq!(heard.lock().unwrap().last().unwrap().1.unwrap().1, 49151.0 / 65535.0);
    esp_soc::SocBus::reboot(b, [0; 6]);
    assert_eq!(heard.lock().unwrap().last(), Some(&(4, None)));
}
