//! What firmware and the page see of the Tab5s, built from their `device.toml`: the RX8130CE is
//! the board's clock (`--epoch` sets it, else it starts at the host's time) and the BMI270 its IMU.
use board_kit::Board;

fn boards() -> Vec<(String, Board)> {
    m5stack::devices().into_iter().filter(|d| d.id().starts_with("tab5")).map(|d| (d.id().to_string(), (d.build)())).collect()
}

#[test]
fn the_clock_and_the_imu_are_the_boards() {
    let all = boards();
    assert_eq!(all.len(), 4);
    for (id, b) in all { assert!(b.rtc.is_some() && b.imu.is_some(), "{id}"); }
}
