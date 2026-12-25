//! The C6 as a co-processor behind its enable.
use esp_periph::sdio_slave::{self, HostCard, SdioSlave};
use esp_periph::sdmmc::SdCard;
use esp_soc::coproc::{Coprocessor, MachineCoprocessor};

/// While the enable is low the chip is dead on its SDIO lines too; after it the card is there, and
/// the host has to find it again.
#[test]
fn a_chip_held_in_reset_does_not_answer_its_host() {
    let mut m = esp32c6::machine([2, 0, 0, 0, 0, 1], 4 << 20);
    let link = sdio_slave::link();
    m.bus.periph.sdio = SdioSlave::new(link.clone());
    let mut card = HostCard::new(link);
    let mut chip = MachineCoprocessor::new(m, |_| {});
    let select = |c: &mut HostCard| [(5, 0), (3, 0), (7, 1 << 16), (52, 0)].iter().map(|&(i, arg)| c.command(i, arg).is_some()).collect::<Vec<_>>();
    assert_eq!(select(&mut card), [true; 4]);
    chip.set_enable(false);
    assert_eq!(select(&mut card), [false; 4]);
    chip.set_enable(true);
    assert!(card.command(52, 0).is_none(), "the card started over");
    assert_eq!(select(&mut card), [true; 4]);
}
