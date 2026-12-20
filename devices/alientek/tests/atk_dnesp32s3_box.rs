//! What firmware sees of the ATK-DNESP32S3-BOX's expander.

/// P0.5 reads high at reset, so xiaozhi takes the board for the ES8311 version.
#[test]
fn p0_5_reads_high_so_xiaozhi_takes_the_es8311_version() {
    assert_ne!(chips::io_expander::xl9555::new().levels()[0] & (1 << 5), 0);
}
