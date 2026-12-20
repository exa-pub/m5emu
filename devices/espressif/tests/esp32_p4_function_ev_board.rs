//! What firmware sees of the ESP32-P4-Function-EV-Board's panel, built from its `device.toml`.
use esp_soc::board::BoardModel;

/// DCS packets reach the panel; the DSI host's video stream becomes the picture.
#[test]
fn the_panel_hears_dsi_and_shows_the_stream() {
    let mut b = (espressif::devices().into_iter().find(|d| d.id() == "esp32-p4x-function-ev-board").unwrap().build)();
    b.dsi_packet(0x05, &[0x11, 0], 1);
    b.dsi_packet(0x05, &[0x29, 0], 1);
    let mut frame = vec![0u8; 1024 * 600 * 2];
    frame[0] = 0x1f; // one blue pixel, RGB565 little-endian
    b.lcd_frame(1024, 600, &frame);
    let (w, h, px, _) = b.display().unwrap();
    assert_eq!((w, h), (1024, 600));
    assert_ne!(px[0], 0);
}
