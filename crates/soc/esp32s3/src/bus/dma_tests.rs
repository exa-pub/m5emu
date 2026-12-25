use super::*;

const DESC: u32 = DRAM_LOW;
const INPUT: u32 = DRAM_LOW + 0x100;
const RX_DESC: u32 = DRAM_LOW + 0x200;
const OUTPUT: u32 = DRAM_LOW + 0x300;

fn bus_with_out(peripheral: u32, length: u32, next: u32) -> SocBus {
    let mut bus = SocBus::new(1024, 1024, [0; 6]);
    bus.write32(DESC, (1 << 31) | (length << 12) | length).unwrap();
    bus.write32(DESC + 4, INPUT).unwrap();
    bus.write32(DESC + 8, next).unwrap();
    let ch = &mut bus.periph.gdma.out[0];
    ch.running = true; ch.peri_sel = peripheral; ch.desc = DESC;
    bus
}

fn arm_aes_input(bus: &mut SocBus, capacity: u32, next: u32) {
    bus.write32(RX_DESC, (1 << 31) | capacity).unwrap();
    bus.write32(RX_DESC + 4, OUTPUT).unwrap();
    bus.write32(RX_DESC + 8, next).unwrap();
    let ch = &mut bus.periph.gdma.inp[0];
    ch.running = true; ch.peri_sel = 6; ch.desc = RX_DESC;
}

#[test]
fn empty_streaming_descriptor_cycles_raise_error_and_stop() {
    for peripheral in [3, 4, 5] {
        let mut bus = bus_with_out(peripheral, 0, DESC);
        match peripheral {
            3 | 4 => {
                let i2s = if peripheral == 3 { &mut bus.periph.i2s0 } else { &mut bus.periph.i2s1 };
                i2s.write(0x2c, 15 << 13); i2s.write(0x54, (1 << 16) | 3); i2s.write(0x24, 4); i2s.sample_rate = crate::periph::CPU_HZ as u32;
                bus.dma_i2s_step(1);
            }
            _ => {
                bus.periph.lcd_cam.lcd_user = 1 << 27;
                bus.periph.lcd_cam.lcd_ctrl = 1 << 31;
                bus.periph.lcd_cam.lcd_ctrl1 = 511 << 8;
                bus.dma_lcd_step(1);
            }
        }
        assert!(!bus.periph.gdma.out[0].running, "peripheral {peripheral}");
        assert_ne!(bus.periph.gdma.out[0].int_raw & (1 << 2), 0);
        assert!(bus.irq_dirty);
    }
}

#[test]
fn finite_i2s_work_can_read_a_nonempty_ring() {
    let mut bus = bus_with_out(3, 4, DESC);
    bus.write32(INPUT, 0x1234).unwrap();
    bus.periph.i2s0.write(0x2c, 15 << 13);
    bus.periph.i2s0.write(0x54, (1 << 16) | 3);
    bus.periph.i2s0.write(0x24, 4);
    bus.periph.i2s0.sample_rate = crate::periph::CPU_HZ as u32;
    bus.dma_i2s_step(2);
    assert!(bus.periph.gdma.out[0].running);
    assert_eq!(bus.periph.gdma.out[0].int_raw & (1 << 2), 0);
    assert_eq!(bus.periph.i2s0.pcm, [0x1234, 0, 0x1234, 0], "both slots of two frames");
}

/// esp-hal leaves OUT_AUTO_WRBACK off, checks the owner and starts the same list again.
#[test]
fn crypto_descriptors_keep_their_owner_without_auto_writeback() {
    for writeback in [false, true] {
        let mut bus = bus_with_out(7, 64, 0);
        bus.write32(DESC, 1 << 31 | 1 << 30 | 64 << 12 | 64).unwrap();
        bus.periph.gdma.out[0].conf0 = u32::from(writeback) << 2;
        bus.periph.gdma.out[0].conf1 = 1 << 12;
        bus.periph.sha.block_num = 1;
        bus.sha_dma_step();
        assert_eq!((bus.periph.sha.blocks, bus.read32(DESC).unwrap() >> 31), (1, u32::from(!writeback)));
    }
}

#[test]
fn crypto_cycles_do_not_hash_or_encrypt_partial_input() {
    for peripheral in [6, 7] {
        for length in [0, 16] {
            let mut bus = bus_with_out(peripheral, length, DESC);
            if peripheral == 6 {
                arm_aes_input(&mut bus, 64, 0);
                bus.aes_dma_step();
                assert_eq!(bus.periph.aes.blocks, 0);
                assert_eq!(bus.periph.aes.int_raw, 0);
            } else {
                bus.periph.sha.block_num = 1;
                bus.sha_dma_step();
                assert_eq!(bus.periph.sha.blocks, 0);
                assert!(!bus.periph.sha.busy);
            }
            assert!(!bus.periph.gdma.out[0].running);
            assert_ne!(bus.periph.gdma.out[0].int_raw & (1 << 2), 0);
        }
    }
}

#[test]
fn aes_empty_destination_cycle_is_not_reported_as_success() {
    let mut bus = bus_with_out(6, 16, 0);
    arm_aes_input(&mut bus, 0, RX_DESC);
    bus.aes_dma_step();
    assert!(!bus.periph.gdma.inp[0].running);
    assert_eq!(bus.periph.gdma.inp[0].int_raw, 1 << 3);
    assert_eq!(bus.periph.aes.int_raw, 0);
}

#[test]
fn sha_rejects_oversized_and_short_input_without_allocating_a_padded_message() {
    for blocks in [u32::MAX, 1] {
        let mut bus = bus_with_out(7, 0, 0);
        bus.periph.sha.block_num = blocks;
        bus.sha_dma_step();
        assert_eq!(bus.periph.sha.blocks, 0);
        assert!(!bus.periph.gdma.out[0].running);
        assert_eq!(bus.periph.gdma.out[0].int_raw & (1 << 2), 1 << 2);
    }
}

#[test]
fn crypto_descriptor_read_fault_stops_channel() {
    for peripheral in [6, 7] {
        let mut bus = bus_with_out(peripheral, 0, 0);
        bus.periph.gdma.out[0].desc = DRAM_HIGH;
        if peripheral == 6 { arm_aes_input(&mut bus, 16, 0); bus.aes_dma_step(); }
        else { bus.periph.sha.block_num = 1; bus.sha_dma_step(); }
        assert!(!bus.periph.gdma.out[0].running);
        assert_eq!(bus.periph.gdma.out[0].int_raw, 1 << 2);
    }
}

#[test]
fn aes_dma_scatters_across_descriptors_and_marks_only_final_eof() {
    let mut bus = bus_with_out(6, 16, 0);
    arm_aes_input(&mut bus, 8, RX_DESC + 16);
    bus.write32(RX_DESC + 16, (1 << 31) | 8).unwrap();
    bus.write32(RX_DESC + 20, OUTPUT + 8).unwrap();
    bus.write32(RX_DESC + 24, 0).unwrap();
    bus.aes_dma_step();
    let actual: Vec<_> = (0..16).map(|i| bus.read8(OUTPUT + i).unwrap()).collect();
    assert_eq!(actual, [0x66, 0xe9, 0x4b, 0xd4, 0xef, 0x8a, 0x2c, 0x3b, 0x88, 0x4c, 0xfa, 0x59, 0xca, 0x34, 0x2b, 0x2e]);
    assert_eq!(bus.read32(RX_DESC).unwrap() >> 30, 0);
    assert_eq!(bus.read32(RX_DESC + 16).unwrap() >> 30, 1);
    assert_eq!(bus.periph.gdma.inp[0].eof_desc, RX_DESC + 16);
    assert!(!bus.periph.gdma.inp[0].running);
    assert_eq!(bus.periph.aes.state, 2);
    assert_eq!(bus.periph.aes.int_raw, 1);
    assert_eq!(bus.periph.gdma.inp[0].int_raw, 0x3);
}

#[test]
fn sha_dma_hashes_exact_requested_message() {
    let mut bus = bus_with_out(7, 64, 0);
    let mut padded = [0; 64];
    padded[..4].copy_from_slice(b"abc\x80");
    padded[63] = 24;
    bus.load_bytes(INPUT, &padded).unwrap();
    bus.periph.sha.block_num = 1;
    bus.periph.sha.dma_first = true;
    bus.sha_dma_step();
    assert_eq!(&bus.periph.sha.h[..8], &[0xba7816bf, 0x8f01cfea, 0x414140de, 0x5dae2223, 0xb00361a3, 0x96177a9c, 0xb410ff61, 0xf20015ad]);
    assert_eq!(bus.periph.sha.blocks, 1);
    assert_eq!(bus.periph.gdma.out[0].int_raw & (1 << 2), 0);
}

#[test]
fn i2s_32_bit_stereo_consumes_eight_bytes_and_keeps_the_high_sample_bits() {
    let mut bus = bus_with_out(3, 16, 0);
    bus.write32(INPUT, 0x1234_5678).unwrap();
    bus.write32(INPUT + 4, 0xaaaa_bbbb).unwrap();
    bus.write32(INPUT + 8, 0xfedc_ba98).unwrap();
    bus.write32(INPUT + 12, 0xcccc_dddd).unwrap();
    bus.periph.i2s0.write(0x2c, (31 << 13) | (31 << 18) | (31 << 24));
    bus.periph.i2s0.write(0x54, (1 << 16) | 3);
    bus.periph.i2s0.write(0x24, 4);
    bus.periph.i2s0.sample_rate = crate::periph::CPU_HZ as u32;
    bus.dma_i2s_step(1);
    assert_eq!(bus.periph.gdma.out[0].buf_pos, 8);
    assert_eq!(bus.periph.i2s0.pcm, [0x1234, 0xaaaau16 as i16]);
    bus.dma_i2s_step(1);
    assert_eq!(bus.periph.gdma.out[0].buf_pos, 16);
    assert_eq!(bus.periph.i2s0.pcm, [0x1234, 0xaaaau16 as i16, 0xfedcu16 as i16, 0xccccu16 as i16]);
}

#[test]
fn aes_dma_rejects_mmio_destination_before_writing_any_register() {
    let mut bus = bus_with_out(6, 16, 0);
    arm_aes_input(&mut bus, 16, 0);
    bus.write32(RX_DESC + 4, 0x6000_4004).unwrap(); // GPIO_OUT
    bus.aes_dma_step();
    assert_eq!(bus.periph.gpio.out, 0);
    assert_eq!(bus.periph.gpio.enable, 0);
    assert!(!bus.periph.gdma.inp[0].running);
    assert_eq!(bus.periph.gdma.inp[0].int_raw, 1 << 3);
    assert_eq!(bus.periph.aes.int_raw, 0);
}

#[test]
fn streaming_dma_buffer_faults_raise_error_instead_of_emitting_zeros() {
    for peripheral in [3, 5] {
        let mut bus = bus_with_out(peripheral, 16, 0);
        bus.write32(DESC + 4, DRAM_HIGH).unwrap();
        if peripheral == 3 {
            bus.periph.i2s0.write(0x2c, 15 << 13);
            bus.periph.i2s0.write(0x54, (1 << 16) | 3);
            bus.periph.i2s0.write(0x24, 4);
            bus.periph.i2s0.sample_rate = crate::periph::CPU_HZ as u32;
            bus.dma_i2s_step(1);
            assert!(bus.periph.i2s0.pcm.is_empty());
        } else {
            bus.periph.lcd_cam.lcd_user = 1 << 27;
            bus.periph.lcd_cam.lcd_ctrl = 1 << 31;
            bus.periph.lcd_cam.lcd_ctrl1 = 511 << 8;
            bus.dma_lcd_step(1);
            assert_eq!(bus.periph.lcd_cam.lcd_frames, 0);
        }
        assert!(!bus.periph.gdma.out[0].running);
        assert_eq!(bus.periph.gdma.out[0].int_raw, 1 << 2);
    }
}

#[test]
fn crypto_owner_check_is_controlled_by_conf1() {
    for check_owner in [false, true] {
        for input_side in [false, true] {
            let mut bus = bus_with_out(6, 16, 0);
            arm_aes_input(&mut bus, 16, 0);
            let (desc, conf1) = if input_side {
                (RX_DESC, &mut bus.periph.gdma.inp[0].conf1)
            } else { (DESC, &mut bus.periph.gdma.out[0].conf1) };
            *conf1 = if check_owner { 1 << 12 } else { 0 };
            let control = bus.read32(desc).unwrap();
            bus.write32(desc, control & !(1 << 31)).unwrap();
            bus.aes_dma_step();
            assert_eq!(bus.periph.aes.state == 2, !check_owner);
        }
    }
}

use std::sync::Arc;
const FIRST_DESC: u32 = DRAM_LOW + 0x1000;
const M2M_DST: u32 = DRAM_LOW + 0x2000;
fn m2m_desc(bus: &mut SocBus, addr: u32, control: u32, buffer: u32, next: u32) {
    for (offset, word) in [(0, control), (4, buffer), (8, next)] { bus.write32(addr + offset, word).unwrap(); }
}

#[derive(emu_snap::Snap)]
struct CameraBoard(Option<Arc<Vec<u8>>>);
impl crate::board::BoardModel for CameraBoard {
    fn name(&self) -> &'static str { "camera-test" }
    fn camera_frame(&mut self) -> Option<(u32, u32, Arc<Vec<u8>>)> {
        self.0.clone().map(|frame| (4, 1, frame))
    }
}

/// What the first RGB frame puts on the data lines, of the bytes 11 22 33 44, with `order` in LCD_USER.
fn rgb_lines(order: u32) -> Vec<u8> {
    #[derive(Clone, Default, emu_snap::Snap)]
    struct Lines(Arc<std::sync::Mutex<Vec<u8>>>);
    impl crate::board::BoardModel for Lines {
        fn name(&self) -> &'static str { "lines-test" }
        fn lcd_frame(&mut self, _width: u32, _height: u32, frame: &[u8]) { *self.0.lock().unwrap() = frame.to_vec(); }
    }
    let mut bus = SocBus::new(8192, 1024, [0; 6]);
    let seen = Lines::default();
    bus.board = Box::new(seen.clone());
    for (i, b) in [0x11, 0x22, 0x33, 0x44].into_iter().enumerate() { bus.write8(FIRST_DESC + i as u32, b).unwrap(); }
    m2m_desc(&mut bus, DESC, (1 << 31) | (4 << 12) | 4, FIRST_DESC, DESC);
    let ch = &mut bus.periph.gdma.out[0];
    ch.running = true; ch.peri_sel = 5; ch.desc = DESC;
    let cam = &mut bus.periph.lcd_cam;
    cam.write(0x1c, (1 << 31) | (1 << 21));                     // RGB mode, one active line of two
    cam.write(0x20, ((if order & (1 << 23) != 0 { 1 } else { 3 }) << 8) | (7 << 20));
    cam.write(0x14, (1 << 27) | order);
    let (_, _, _, frame_cycles) = bus.periph.lcd_cam.lcd_geometry();
    bus.dma_lcd_step(frame_cycles);
    let got = seen.0.lock().unwrap().clone();
    got
}

/// The byte and bit order of LCD_USER acts on whatever the LCD sends (TRM v1.8, table 29.3-2),
/// an RGB panel's pixels included.
#[test]
fn an_rgb_frame_goes_out_in_the_byte_and_bit_order_of_lcd_user() {
    const WIDE: u32 = 1 << 23;
    assert_eq!(rgb_lines(WIDE), [0x11, 0x22, 0x33, 0x44]);
    assert_eq!(rgb_lines(WIDE | 1 << 22), [0x22, 0x11, 0x44, 0x33], "LCD_BYTE_ORDER");
    assert_eq!(rgb_lines(WIDE | 1 << 21), [0x44, 0x88, 0x22, 0xcc], "LCD_BIT_ORDER: D15..D0 to D0..D15");
    assert_eq!(rgb_lines(0), [0x11, 0x22, 0x33, 0x44], "an 8-bit bus");
    assert_eq!(rgb_lines(1 << 22), [0x11, 0x22, 0x33, 0x44], "LCD_BYTE_ORDER is for 16 bits");
    assert_eq!(rgb_lines(1 << 19), [0x22, 0x11, 0x44, 0x33], "LCD_8BITS_ORDER");
    assert_eq!(rgb_lines(1 << 21), [0x88, 0x44, 0xcc, 0x22]);
}

#[derive(emu_snap::Snap)]
struct GlassBoard(Vec<Vec<u8>>);
impl crate::board::BoardModel for GlassBoard {
    fn name(&self) -> &'static str { "glass-test" }
    fn lcd_frame(&mut self, _width: u32, _height: u32, frame: &[u8]) { self.0.push(frame.to_vec()); }
    fn report(&self) -> String { format!("{}", self.0.iter().filter(|f| f.iter().enumerate().all(|(i, b)| *b == (i % 251) as u8)).count()) }
}

/// The RGB driver with a DMA restart at every VSYNC (CONFIG_LCD_RGB_RESTART_IN_VSYNC): it resets the
/// FIFO and starts the channel again 17 pixels into the frame buffer (IDF v5.5
/// esp_lcd_panel_rgb.c L917-926), somewhere in the blanking. Every frame is whole all the same.
#[test]
fn an_rgb_frame_survives_a_dma_restart_in_the_blanking() {
    const BYTES: u32 = 64 * 16 * 2;
    let mut bus = SocBus::new(8192, 1024, [0; 6]);
    bus.board = Box::new(GlassBoard(Vec::new()));
    for i in 0..BYTES { bus.write8(FIRST_DESC + i, (i % 251) as u8).unwrap(); }
    // the frame buffer's descriptor, looping, and the restart one behind the FIFO's 17 pixels
    m2m_desc(&mut bus, DESC, (1 << 31) | (BYTES << 12) | BYTES, FIRST_DESC, DESC);
    m2m_desc(&mut bus, RX_DESC, (1 << 31) | ((BYTES - 34) << 12) | (BYTES - 34), FIRST_DESC + 34, DESC);
    let ch = &mut bus.periph.gdma.out[0];
    ch.running = true; ch.peri_sel = 5; ch.desc = DESC;
    let cam = &mut bus.periph.lcd_cam;
    cam.write(0x1c, (1 << 31) | (15 << 11) | (23 << 21));       // RGB mode, 16 active lines of 24
    cam.write(0x20, (63 << 8) | (79 << 20));                    // 64 pixels of 80
    cam.write(0x14, (1 << 27) | (1 << 23));                     // start, two bytes a pixel
    let (_, _, _, frame_cycles) = bus.periph.lcd_cam.lcd_geometry();
    let blank = bus.periph.lcd_cam.lcd_blanking(frame_cycles);
    let (step, mut serve_in, mut frames) = (frame_cycles / 97, None, 0u64);
    while frames < 8 {
        bus.dma_lcd_step(step);
        if bus.periph.lcd_cam.int_raw & 1 != 0 {
            bus.periph.lcd_cam.int_raw = 0;
            serve_in = Some(blank / 9 * frames);                // the interrupt's latency
            frames += 1;
        }
        match serve_in {
            Some(left) if left < step => {
                bus.periph.lcd_cam.write(0x18, 1 << 27);
                let ch = &mut bus.periph.gdma.out[0];
                ch.running = true; ch.desc = RX_DESC; ch.buf_pos = 0;
                serve_in = None;
            }
            Some(left) => serve_in = Some(left - step),
            None => {}
        }
    }
    assert_eq!(bus.board.report(), "8", "whole frames of 8");
}

#[test]
fn camera_untouched_lcd_cam_does_no_work() {
    #[derive(emu_snap::Snap)]
    struct NoCameraWork;
    impl crate::board::BoardModel for NoCameraWork {
        fn name(&self) -> &'static str { "no-camera-work" }
        fn camera_frame(&mut self) -> Option<(u32, u32, Arc<Vec<u8>>)> {
            panic!("untouched LCD_CAM must not query the board");
        }
    }
    let mut bus = SocBus::new(4 << 20, 0, [1, 2, 3, 4, 5, 6]);
    bus.board = Box::new(NoCameraWork);
    for cycles in [1, 1000, bus.periph.lcd_cam.frame_cycles, u64::MAX] {
        bus.dma_cam_step(cycles);
        assert_eq!(bus.periph.lcd_cam.acc, 0);
        assert_eq!(bus.periph.lcd_cam.frames, 0);
        assert_eq!(bus.periph.lcd_cam.int_raw, 0);
        assert!(bus.periph.lcd_cam.cam_frame().is_none());
    }
    bus.periph.lcd_cam.write(0x64, 1 << 2);
    bus.periph.lcd_cam.write(0x64, 0);
    bus.dma_cam_step(u64::MAX);
    assert_eq!(bus.periph.lcd_cam.acc, 0, "disabling VSYNC before a frame returns to idle");
}

#[test]
fn camera_vsync_starts_capture_and_streams_partial_descriptors() {
    for (reverse, vsync_eof) in [(false, false), (true, true)] {
        let mut bus = SocBus::new(4 << 20, 0, [1, 2, 3, 4, 5, 6]);
        bus.board = Box::new(CameraBoard(Some(Arc::new(vec![1, 2, 3, 4, 5, 6, 7, 8]))));
        bus.periph.lcd_cam.set_clock_enabled(true);
    bus.periph.lcd_cam.write(0x04, 1 << 29);
    bus.periph.lcd_cam.frame_cycles = 1000;
        bus.periph.lcd_cam.write(0x64, 1 << 2);
        assert!(bus.cadence_active());
        for _ in 0..3 {
            bus.periph.lcd_cam.write(0x08, 0);
            bus.periph.lcd_cam.write(0x70, u32::MAX);
            bus.dma_cam_step(1000 - bus.periph.lcd_cam.acc);
            assert!(bus.periph.lcd_cam.irq(), "VSYNC before CAM_START or GDMA");
            bus.periph.lcd_cam.write(0x70, 1 << 2);
            m2m_desc(&mut bus, FIRST_DESC, (1 << 31) | 3, M2M_DST, FIRST_DESC + 12);
            m2m_desc(&mut bus, FIRST_DESC + 12, (1 << 31) | 5, M2M_DST + 3, 0);
            bus.periph.gdma.write(0x48, 5);
            bus.periph.gdma.write(0x20, (FIRST_DESC & 0xfffff) | (1 << 22));
            bus.periph.lcd_cam.write(0x04, (1 << 29) | (u32::from(reverse) << 6) | (u32::from(vsync_eof) << 8));
            bus.periph.lcd_cam.write(0x08, (1 << 29) | 7);
            bus.dma_cam_step(50);
            assert_eq!(bus.periph.gdma.inp[0].buf_pos, 0, "blanking");
            bus.dma_cam_step(125);
            assert_eq!(bus.periph.gdma.inp[0].buf_pos, 2);
            assert_eq!(bus.read32(FIRST_DESC).unwrap() >> 31, 1);
            bus.dma_cam_step(375);
            if vsync_eof { bus.dma_cam_step(450); }
            assert_eq!(bus.read32(FIRST_DESC).unwrap(), 3 | (3 << 12));
            assert_eq!(bus.read32(FIRST_DESC + 12).unwrap(), 5 | (5 << 12) | (1 << 30));
            assert_eq!(bus.periph.gdma.inp[0].int_raw & 3, 3);
            assert_eq!(bus.periph.gdma.inp[0].eof_desc, FIRST_DESC + 12);
            for i in 0..8 {
                let byte = (i + 1) as u8;
                assert_eq!(bus.read8(M2M_DST + i).unwrap(), if reverse { byte.reverse_bits() } else { byte });
            }
        }
    }
}

#[test]
fn camera_sensor_clock_survives_stop_reset_and_dma_failure() {
    let mut bus = SocBus::new(4 << 20, 0, [1, 2, 3, 4, 5, 6]);
    bus.periph.lcd_cam.set_clock_enabled(true);
    bus.periph.lcd_cam.write(0x04, 1 << 29);
    bus.periph.lcd_cam.frame_cycles = 1000;
    bus.periph.lcd_cam.write(0x64, 1 << 2);
    bus.dma_cam_step(1000);
    assert_eq!(bus.periph.lcd_cam.int_raw, 0, "no sensor frame");
    bus.board = Box::new(CameraBoard(Some(Arc::new(vec![42; 8]))));
    bus.dma_cam_step(500);
    bus.periph.lcd_cam.write(0x08, 1 << 30);
    bus.dma_cam_step(500);
    assert_eq!(bus.periph.lcd_cam.int_raw, 1 << 2);
    bus.periph.lcd_cam.write(0x70, 1 << 2);
    bus.periph.lcd_cam.write(0x08, (1 << 29) | 7);
    bus.periph.gdma.write(0x48, 5);
    m2m_desc(&mut bus, FIRST_DESC, 1 << 31, M2M_DST, FIRST_DESC);
    bus.periph.gdma.write(0x20, (FIRST_DESC & 0xfffff) | (1 << 22));
    bus.dma_cam_step(550);
    assert_eq!(bus.periph.gdma.inp[0].int_raw & (1 << 3), 1 << 3);
    bus.dma_cam_step(450);
    assert_eq!(bus.periph.lcd_cam.int_raw, 1 << 2, "DMA fault must not stop VSYNC");
    bus.periph.lcd_cam.write(0x08, 0);
    bus.periph.lcd_cam.write(0x70, 1 << 2);
    bus.dma_cam_step(1000);
    assert_eq!(bus.periph.lcd_cam.int_raw, 1 << 2);
}

#[test]
fn camera_stopped_capture_does_not_pause_or_replay_sensor_bytes() {
    let mut bus = SocBus::new(4 << 20, 0, [1, 2, 3, 4, 5, 6]);
    bus.board = Box::new(CameraBoard(Some(Arc::new(vec![1, 2, 3, 4, 5, 6, 7, 8]))));
    bus.periph.lcd_cam.set_clock_enabled(true);
    bus.periph.lcd_cam.write(0x04, 1 << 29);
    bus.periph.lcd_cam.frame_cycles = 1000;
    bus.periph.lcd_cam.write(0x64, 1 << 2);
    m2m_desc(&mut bus, FIRST_DESC, (1 << 31) | 8, M2M_DST, 0);
    bus.periph.gdma.write(0x48, 5);
    bus.periph.gdma.write(0x20, (FIRST_DESC & 0xfffff) | (1 << 22));
    bus.dma_cam_step(1000);
    bus.periph.lcd_cam.write(0x64, 0); // The published frame still advances with capture stopped.
    bus.dma_cam_step(175);
    assert_eq!(bus.periph.gdma.inp[0].buf_pos, 0);
    bus.periph.lcd_cam.write(0x08, (1 << 29) | 7);
    bus.dma_cam_step(125);
    assert_eq!(bus.read16(M2M_DST).unwrap(), 0x0403);
    bus.periph.lcd_cam.write(0x08, 0);
    bus.dma_cam_step(250);
    assert_eq!(bus.periph.gdma.inp[0].buf_pos, 2);
    bus.board = Box::new(CameraBoard(None));
    bus.periph.lcd_cam.write(0x70, 1 << 2);
    bus.dma_cam_step(450);
    assert_eq!(bus.periph.lcd_cam.int_raw, 0);
    assert!(bus.periph.lcd_cam.cam_frame().is_none());
}

fn camera_bus(bytes: Vec<u8>) -> SocBus {
    let mut bus = SocBus::new(4 << 20, 0, [0; 6]);
    bus.board = Box::new(CameraBoard(Some(Arc::new(bytes))));
    bus.write32(0x600c_001c, 1 << 8).unwrap();
    bus.write32(0x600c_0024, 0).unwrap();
    bus.periph.lcd_cam.write(0x04, 1 << 29);
    bus.periph.lcd_cam.write(0x64, 1 << 2);
    bus.periph.lcd_cam.frame_cycles = 1000;
    bus.periph.gdma.write(0x48, 5);
    bus
}

#[test]
fn camera_vsync_eof_realigns_a_mid_frame_start() {
    let mut bus = camera_bus((1..=8).collect());
    bus.periph.lcd_cam.write(0x04, (1 << 29) | (1 << 8));
    bus.periph.lcd_cam.write(0x08, (1 << 29) | 1); // byte count must be ignored
    for i in 0..3 {
        m2m_desc(&mut bus, FIRST_DESC + i * 12, (1 << 31) | 16, M2M_DST + i * 16, FIRST_DESC + ((i + 1) % 3) * 12);
    }
    bus.dma_cam_step(1000);
    bus.dma_cam_step(300); // blanking + four bytes before DMA is armed
    bus.periph.gdma.write(0x20, (FIRST_DESC & 0xfffff) | (1 << 22));
    bus.dma_cam_step(250);
    assert_eq!(bus.periph.gdma.inp[0].rx_eof_pos, 4);
    assert_eq!(bus.periph.gdma.inp[0].int_raw & 2, 0, "VS_EOF waits for VSYNC");
    bus.dma_cam_step(450);
    assert_eq!(bus.read32(FIRST_DESC).unwrap(), 16 | (4 << 12) | (1 << 30));
    assert_eq!(bus.periph.gdma.inp[0].rx_eof_pos, 0);
    assert_eq!(bus.read32(M2M_DST).unwrap(), 0x08070605);
    for i in 1..3 {
        bus.dma_cam_step(550);
        bus.dma_cam_step(450);
        assert_eq!(bus.read32(FIRST_DESC + i * 12).unwrap(), 16 | (8 << 12) | (1 << 30));
        assert_eq!(bus.read32(M2M_DST + i * 16).unwrap(), 0x04030201);
        assert_eq!(bus.read32(M2M_DST + i * 16 + 4).unwrap(), 0x08070605);
    }
}

#[test]
fn camera_ring_has_multiple_eofs_per_frame_and_resets_each_counter() {
    let mut bus = camera_bus((1..=12).collect());
    bus.periph.lcd_cam.write(0x08, (1 << 29) | 2);
    for i in 0..4 { m2m_desc(&mut bus, FIRST_DESC + i * 12, (1 << 31) | 8, M2M_DST + i * 8, FIRST_DESC + ((i + 1) % 4) * 12); }
    bus.periph.gdma.write(0x20, (FIRST_DESC & 0xfffff) | (1 << 22));
    for _ in 0..2 {
        bus.dma_cam_step(1000 - bus.periph.lcd_cam.acc);
        bus.dma_cam_step(50);
        for i in 0..4 {
            bus.periph.gdma.write(0x14, u32::MAX);
            bus.dma_cam_step(125);
            assert_eq!(bus.periph.gdma.inp[0].int_raw & 3, 3);
            assert_eq!(bus.periph.gdma.inp[0].eof_desc, FIRST_DESC + i * 12);
            assert_eq!(bus.periph.gdma.inp[0].rx_eof_pos, 0);
            assert_eq!(bus.read32(FIRST_DESC + i * 12).unwrap(), 8 | (3 << 12) | (1 << 30));
            for j in 0..3 { assert_eq!(bus.read8(M2M_DST + i * 8 + j).unwrap(), (i * 3 + j + 1) as u8); }
        }
    }
    for reset in [false, true] {
        bus.dma_cam_step(1000 - bus.periph.lcd_cam.acc);
        bus.dma_cam_step(100); // one received byte, no EOF
        assert_eq!(bus.periph.gdma.inp[0].rx_eof_pos, 1);
        if reset { bus.periph.gdma.write(0, 1); }
        else { bus.periph.gdma.write(0x20, (FIRST_DESC & 0xfffff) | (1 << 22)); }
        assert_eq!(bus.periph.gdma.inp[0].rx_eof_pos, 0);
        assert_eq!(bus.periph.gdma.inp[0].buf_pos, 0);
    }
}

#[test]
fn camera_blanking_owner_modes_clock_reset_and_idle() {
    let mut bus = camera_bus(vec![42; 40]);
    m2m_desc(&mut bus, FIRST_DESC, 40, M2M_DST, 0); // CPU-owned
    bus.periph.gdma.write(4, 1 << 12);
    bus.periph.gdma.write(0x20, (FIRST_DESC & 0xfffff) | (1 << 22));
    bus.periph.lcd_cam.write(0x08, (1 << 29) | 39);
    bus.dma_cam_step(1000);
    bus.dma_cam_step(50); // would produce four bytes without blanking
    assert_eq!(bus.periph.gdma.inp[0].int_raw, 0);
    bus.dma_cam_step(50);
    assert_eq!(bus.periph.gdma.inp[0].int_raw & (1 << 3), 1 << 3);
    assert_eq!(bus.read32(M2M_DST).unwrap(), 0);
    for mode in [24, 28] {
        m2m_desc(&mut bus, FIRST_DESC, (1 << 31) | 40, M2M_DST, 0);
        bus.periph.gdma.write(0x20, (FIRST_DESC & 0xfffff) | (1 << 22));
        bus.periph.lcd_cam.write(0x08, (1 << 29) | (1 << mode) | 39);
        bus.dma_cam_step(1000 - bus.periph.lcd_cam.acc);
        let dropped = bus.periph.lcd_cam.dropped;
        bus.dma_cam_step(300); bus.dma_cam_step(250);
        assert_eq!(bus.periph.lcd_cam.dropped, dropped + 1);
        assert_eq!(bus.read32(M2M_DST).unwrap(), 0);
    }
    bus.periph.lcd_cam.write(0x08, (1 << 30) | (1 << 29));
    assert!(!bus.periph.lcd_cam.running(), "CAM_RESET stops capture without resetting the sensor clock");
    assert_eq!(bus.periph.lcd_cam.read(8) & (1 << 29), 0);
    for (addr, value) in [(0x6004_1004, 0), (0x600c_001c, 0)] {
        bus.write32(addr, value).unwrap();
        let before = bus.periph.lcd_cam.acc;
        bus.dma_cam_step(333);
        assert_eq!(bus.periph.lcd_cam.acc, before, "gated sensor clock");
        bus.write32(addr, if addr == 0x6004_1004 { 1 << 29 } else { 1 << 8 }).unwrap();
    }
    bus.periph.lcd_cam.write(0x64, 0);
    bus.dma_cam_step(1000);
    assert!(!bus.periph.lcd_cam.cam_clock_active());
    let before = bus.periph.lcd_cam.acc;
    bus.dma_cam_step(999);
    assert_eq!(bus.periph.lcd_cam.acc, before, "stopped sensor returns to idle");
}

#[test]
fn camera_partial_slices_resume_unaligned_without_false_ring_exhaustion() {
    let mut bus = camera_bus((0..40).collect());
    m2m_desc(&mut bus, FIRST_DESC, (1 << 31) | 40, M2M_DST, 0);
    bus.periph.gdma.write(0x20, (FIRST_DESC & 0xfffff) | (1 << 22));
    bus.periph.lcd_cam.write(0x08, (1 << 29) | 39);
    bus.dma_cam_step(1007); bus.dma_cam_step(50); bus.dma_cam_step(63);
    assert_eq!(bus.periph.gdma.inp[0].buf_pos, 5);
    bus.dma_cam_step(437);
    for i in 0..40 { assert_eq!(bus.read8(M2M_DST + i).unwrap(), i as u8); }
    assert_eq!(bus.periph.gdma.inp[0].int_raw, 0x3);
    assert!(!bus.periph.gdma.inp[0].running);
}

#[test]
fn camera_receive_leftover_data_reports_ring_exhaustion() {
    let mut bus = camera_bus((0..40).collect());
    m2m_desc(&mut bus, FIRST_DESC, (1 << 31) | 39, M2M_DST, 0);
    bus.periph.gdma.write(0x20, (FIRST_DESC & 0xfffff) | (1 << 22));
    bus.periph.lcd_cam.write(0x08, (1 << 29) | 39);
    bus.dma_cam_step(1000); bus.dma_cam_step(550);
    assert_eq!(bus.periph.gdma.inp[0].int_raw, 0x11);
    assert!(!bus.periph.gdma.inp[0].running);
    assert_eq!((bus.read32(FIRST_DESC).unwrap() >> 12) & 0xfff, 39);
}

#[test]
fn camera_large_frame_slow_clock_progress_does_not_overflow() {
    let mut bus = camera_bus(vec![0x5a; 16_000_000]);
    let period = 1u64 << 40;
    bus.periph.lcd_cam.frame_cycles = period;
    m2m_desc(&mut bus, FIRST_DESC, (1 << 31) | 8, M2M_DST, 0);
    bus.periph.gdma.write(0x20, (FIRST_DESC & 0xfffff) | (1 << 22));
    bus.dma_cam_step(period);
    // Arm capture after 90% of the pixels; the next tick crosses the old u64 product limit.
    bus.periph.lcd_cam.acc = period / 20 + period * 9 / 20;
    bus.periph.lcd_cam.write(0x08, (1 << 29) | 7);
    bus.dma_cam_step(period / 10);
    assert_eq!(bus.read32(M2M_DST).unwrap(), 0x5a5a5a5a);
    assert_eq!(bus.periph.gdma.inp[0].int_raw, 0x13);
}

/// What reaches the board of an i80 transaction: (pins, D/C and words of each phase).
#[derive(Clone, Default, emu_snap::Snap)]
struct I80Board(Arc<std::sync::Mutex<Vec<(esp_soc::board::I80Pins, Vec<(bool, Vec<u16>)>)>>>);
impl crate::board::BoardModel for I80Board {
    fn name(&self) -> &'static str { "i80-test" }
    fn i80_transfer(&mut self, t: &esp_soc::board::I80Transfer) {
        self.0.lock().unwrap().push((t.pins, t.phases.iter().map(|p| (p.dc, p.words.to_vec())).collect()));
    }
}

/// esp_lcd's i80 transaction (esp_lcd_panel_io_i80.c `lcd_start_transaction`): the command in
/// LCD_CMD_VALUE, the parameters through GDMA, D/C low for the command and high for the data
/// (`lcd_ll_set_dc_level(dev, 0, 0, 0, 1)`), WR on GPIO8, D/C on 7, CS on 6, D0 on 39.
#[test]
fn an_i80_transaction_sends_its_command_then_its_dma_data_and_ends_with_trans_done() {
    let mut bus = bus_with_out(5, 3, 0);
    bus.write32(DESC, (1 << 31) | (1 << 30) | (3 << 12) | 3).unwrap();
    bus.write32(INPUT, 0x00_33_22_11).unwrap();
    let seen = I80Board::default();
    bus.board = Box::new(seen.clone());
    for (pin, signal) in [(8, 154), (7, 153), (6, 132), (39, 133)] {
        bus.periph.io_mux.write(4 + 4 * pin, 1 << 12);                     // MCU_SEL = 1: the GPIO matrix
        bus.periph.gpio.func_out_sel[pin as usize] = signal;
    }
    let lcd = 0x6004_1000;
    bus.periph_write(lcd, (3 << 29) | (1 << 9) | 9);                        // PLL_F160M / 1 / 10: a 16 MHz WR
    bus.periph_write(lcd + 0x18, 1 << 28);                                  // CD_DATA_SET: D/C high in the data phase
    bus.periph_write(lcd + 0x64, 1 << 1);                                   // TRANS_DONE enabled
    bus.periph_write(lcd + 0x28, 0x2a);
    bus.periph_write(lcd + 0x14, (1 << 13) | (1 << 24) | (1 << 26) | (1 << 20) | (1 << 27));
    let got = seen.0.lock().unwrap().clone();
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].1, vec![(false, vec![0x2a]), (true, vec![0x11, 0x22, 0x33])]);
    let pins = got[0].0;
    assert_eq!((pins.wr, pins.dc, pins.cs, pins.data[0], pins.data[1]), (1 << 8, 1 << 7, 1 << 6, 39, u8::MAX));
    assert_eq!(bus.periph.lcd_cam.read(0x6c), 0, "the transaction takes its time");
    assert_ne!(bus.periph.lcd_cam.read(0x14) & (1 << 27), 0);
    // 1 command + 3 data + 2 blank cycles at 16 MHz: 90 CPU cycles
    bus.cycles += 90;
    bus.lcd_i80_step();
    assert_eq!(bus.periph.lcd_cam.read(0x6c), 1 << 1);
    assert_eq!(bus.periph.lcd_cam.read(0x14) & (1 << 27), 0, "LCD_START clears");
    assert!(!bus.periph.gdma.out[0].running);
    assert_ne!(bus.periph.gdma.out[0].int_raw & (1 << 1), 0, "OUT_EOF");
}

/// LCD_8BITS_ORDER swaps each pair of bytes (esp_lcd's swap_color_bytes); without
/// LCD_ALWAYS_OUT_EN the data phase lasts LCD_DOUT_CYCLELEN + 1 cycles.
#[test]
fn i80_swizzle_and_a_counted_data_phase() {
    let mut bus = bus_with_out(5, 4, 0);
    bus.write32(DESC, (1 << 31) | (1 << 30) | (4 << 12) | 4).unwrap();
    bus.write32(INPUT, 0x44_33_22_11).unwrap();
    let seen = I80Board::default();
    bus.board = Box::new(seen.clone());
    bus.periph_write(0x6004_1014, (1 << 19) | (1 << 24) | 1 | (1 << 27));
    let got = seen.0.lock().unwrap().clone();
    assert_eq!(got[0].1, vec![(false, vec![0x22, 0x11])]);
}

/// What reaches the board of an endless LCD stream.
#[derive(Clone, Default, emu_snap::Snap)]
struct StreamBoard(Arc<std::sync::Mutex<Vec<u16>>>);
impl crate::board::BoardModel for StreamBoard {
    fn name(&self) -> &'static str { "stream-test" }
    fn lcd_stream(&mut self, _cycle: u64, _pins: &esp_soc::board::I80Pins, words: &[u16]) { self.0.lock().unwrap().extend_from_slice(words); }
    fn lcd_stream_wanted(&mut self, _cycle: u64) -> bool { true }
}

/// A HUB75 driver's set-up (esp-hub75 v0.3.6 `gdma_dma.cpp`): i80 mode, 16-bit, LCD_ALWAYS_OUT_EN,
/// two dummy cycles, a 20 MHz clock (PLL_F160M / 8, CLK_EQU_SYSCLK), and a ring of two descriptors
/// with EOF on the second. The words leave at the clock's pace, over and over; each pass raises
/// OUT_EOF; LCD_START stays set until the firmware clears it, which ends the phase.
#[test]
fn an_always_out_phase_on_a_descriptor_ring_streams_until_lcd_start_is_cleared() {
    const DESC_B: u32 = DESC + 0x40;
    let mut bus = bus_with_out(5, 128, DESC_B);
    bus.write32(DESC_B, (1 << 31) | (1 << 30) | (128 << 12) | 128).unwrap();
    bus.write32(DESC_B + 4, INPUT + 128).unwrap();
    bus.write32(DESC_B + 8, DESC).unwrap();
    for i in 0..128u32 { bus.write16(INPUT + 2 * i, i as u16).unwrap(); }
    let seen = StreamBoard::default();
    bus.board = Box::new(seen.clone());
    let lcd = 0x6004_1000;
    bus.periph_write(lcd, (3 << 29) | (8 << 9) | (1 << 6) | 1);            // PLL_F160M / 8, CLK_EQU_SYSCLK: 20 MHz
    bus.periph_write(lcd + 0x64, 1 << 1);                                   // TRANS_DONE enabled
    let user = (1 << 13) | (1 << 23) | (1 << 24) | (1 << 25) | (1 << 29);   // ALWAYS_OUT, 2BYTE, DOUT, DUMMY (2 cycles)
    bus.periph_write(lcd + 0x14, user | (1 << 27));
    assert!(bus.periph.lcd_cam.i80_stream);
    // the front blank and the dummy cycles, then 1024 words at 12 CPU cycles each: four passes
    bus.cycles += 3 * 12 + 1024 * 12;
    bus.lcd_i80_step();
    let words = seen.0.lock().unwrap().clone();
    assert_eq!(words.len(), 1024);
    assert!(words.chunks(128).all(|pass| pass.iter().copied().eq(0..128u16)), "the ring, pass after pass");
    let ch = bus.periph.gdma.out[0];
    assert!(ch.running);
    assert_eq!((ch.desc, ch.eof_desc), (DESC, DESC_B));
    assert_eq!(ch.int_raw & 0b1011, 0b0011, "OUT_DONE and OUT_EOF, no OUT_TOTAL_EOF");
    assert_eq!(bus.periph.lcd_cam.read(0x6c), 0, "no TRANS_DONE while it streams");
    assert_ne!(bus.periph.lcd_cam.read(0x14) & (1 << 27), 0, "LCD_START stays set");
    // less than a batch later nothing moves; the firmware clears LCD_START: the phase ends
    bus.cycles += 100 * 12;
    bus.lcd_i80_step();
    assert_eq!(seen.0.lock().unwrap().len(), 1024);
    bus.periph_write(lcd + 0x14, user);
    assert!(!bus.periph.lcd_cam.i80_busy());
    assert_eq!(bus.periph.lcd_cam.read(0x6c), 1 << 1);
}

/// Frames through GDMA reach the part on the pin the matrix routes I2S1's data output
/// (I2S1O_SD_OUT, signal 30) to, and the host hears what that part made of them.
#[test]
fn transmitted_frames_reach_the_amplifier_and_the_host() {
    use esp_soc::audio::testing::{frame_bytes, start_16k_stereo, FRAMES, HalfVolume, Played};
    let played = Played::default();
    let mut bus = bus_with_out(4, 16, 0);
    bus.board = Box::new(HalfVolume { pin: 13, played: played.clone() });
    for (k, b) in frame_bytes().chunks(4).enumerate() { bus.write32(INPUT + 4 * k as u32, u32::from_le_bytes(b.try_into().unwrap())).unwrap(); }
    bus.periph.gpio.func_out_sel[13] = 30;
    start_16k_stereo(&mut bus.periph.i2s1);
    bus.dma_i2s_step(crate::periph::CPU_HZ * 4 / 16_000);
    assert_eq!(played.lock().unwrap().as_slice(), [(13, 16_000, 2, FRAMES.to_vec())], "every slot of each frame");
    assert_eq!(esp_soc::SocBus::take_audio(&mut bus), Some((FRAMES.map(|v| v / 2).to_vec(), 16_000, 2)), "the host hears the amplifier");
    assert_eq!(esp_soc::SocBus::take_audio(&mut bus), None, "once");
}

#[test]
fn camera_sees_its_frames_only_through_the_pins_the_matrix_routes() {
    use super::dma::{dvp_seen, DvpSeen};
    let dvp = esp_soc::board::DvpPins { pclk: 13, vsync: 6, href: 7, data: [11, 9, 8, 10, 12, 18, 17, 16] };
    let mut gpio = esp_periph::Gpio::new();
    assert_eq!(dvp_seen(&gpio, &dvp), DvpSeen::NoVsync, "nothing routed");
    gpio.func_in_sel[152] = 0x80 | 6;
    assert_eq!(dvp_seen(&gpio, &dvp), DvpSeen::NoData, "VSYNC alone");
    gpio.func_in_sel[149] = 0x80 | 13;
    gpio.func_in_sel[150] = 0x80 | 7;
    for (i, &p) in dvp.data.iter().enumerate() { gpio.func_in_sel[133 + i] = 0x80 | p as u32; }
    assert_eq!(dvp_seen(&gpio, &dvp), DvpSeen::Data(None), "every line as the sensor drives it");
    // D0 and D1 exchanged, D7 inverted, D6 tied to the constant high
    gpio.func_in_sel[133] = 0x80 | 9;
    gpio.func_in_sel[134] = 0x80 | 11;
    gpio.func_in_sel[140] = 0xc0 | 16;
    gpio.func_in_sel[139] = 0x80 | 0x38;
    let DvpSeen::Data(Some(lut)) = dvp_seen(&gpio, &dvp) else { panic!("a table") };
    assert_eq!(lut[0b0000_0001], 0b1100_0010);
    assert_eq!(lut[0b1000_0000], 0b0100_0000);
}

/// A receive list that ended exactly with the data shows nothing until more data arrives.
#[test]
fn data_after_the_end_of_a_receive_list_raises_dscr_empty() {
    let mut bus = SocBus::new(1024, 1024, [0; 6]);
    arm_aes_input(&mut bus, 8, 0);
    bus.periph.gdma.inp[0].peri_sel = 3;
    assert!(bus.scatter_dma_in(0, &[7; 8], Some(12), false).is_ok());
    let r = bus.periph.gdma.inp[0];
    assert_eq!((r.running, r.int_raw), (false, 0b1), "IN_DONE");
    let ch = bus.periph.gdma.in_channel_for(3).expect("still the I2S's channel");
    assert!(bus.scatter_dma_in(ch, &[7; 8], Some(12), false).is_err());
    assert_eq!(bus.periph.gdma.inp[0].int_raw, 0b1_0001, "IN_DSCR_EMPTY");
}
