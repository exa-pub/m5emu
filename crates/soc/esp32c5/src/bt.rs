//! The C5's Bluetooth LE blocks: the baseband at 0x600A_1000 is the C6's
//! (`esp32c6::ble_bb`: the same `libble_app` code drives the same registers on both chips), and
//! so is the modem's LP timer the controller sleeps by.

/// The modem's low-power timer at 0x600AD000 (`DR_REG_MODEM_PWR0_BASE`): the C6's model, with its arm
/// register at `+0x3C` as this controller writes it (`esp32c6::modem_lp_timer`).
pub use esp32c6::modem_lp_timer::ModemLpTimer;
