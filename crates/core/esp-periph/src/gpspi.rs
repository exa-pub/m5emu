//! GP-SPI2/3 master. The same register block on the S3, C3 and C6.
//!
//! Known discrepancies on the ESP32-S3. The idle clock level reaches the pads only when CMD.UPDATE
//! applies it (as LovyanGFX uses it to clock a read's dummy bit); that the level waits for UPDATE is
//! a guess. A transaction that ends inside a GDMA descriptor leaves the rest of it to the next: the
//! GDMA's FIFO prefetch is not modelled, so OUT_EOF for such a descriptor rises only when the next
//! transaction reads its last byte, and OUT_DSCR_ERR for a first descriptor the CPU owns comes with
//! the transaction, not with OUTLINK_START as on every chip with a GDMA (esp-hal's test
//! test_dma_retries_after_tx_start_error). PSRAM is always in time for a DMA, which on a
//! real S3 it is not (`GpSpi::underflow`, `m5emu --mutate psram-late`).
use crate::device::{Device, WriteEffect};
use crate::regram::RegRam;

/// One complete transfer waiting for the board attached to a GP-SPI host.
#[derive(emu_snap::Snap)]
pub struct GpSpiTransfer {
    /// command and address bytes, then the MOSI data
    pub tx: Vec<u8>,
    pub rx_len: usize,
    /// how many bytes of `tx` are the command and address phases
    pub pre_len: usize,
    /// clocks of the dummy phase between the address and the data
    pub dummy_bits: usize,
    /// length of the data phase, bits (MOSI, MISO or both)
    pub data_bits: usize,
    /// the data phase shifts MOSI out
    pub mosi: bool,
    /// DOUTDIN: MOSI and MISO in the same clocks
    pub full_duplex: bool,
    /// the data comes in on MISO, not on the MOSI line (USER.SIO, 17) or on several lines
    /// (CTRL.FREAD_DUAL/QUAD/OCT, 14 to 16)
    pub single_miso: bool,
    /// MISC.CS_KEEP_ACTIVE (bit 30, esp-idf soc/esp32s3 spi_reg.h): chip select stays asserted afterwards
    pub cs_keep: bool,
    /// DMA_CONF.DMA_RX_ENA (bit 27): the received data goes to the GDMA in-channel as well
    pub dma_rx: bool,
    data_len: usize,
    rx_word_base: usize,
}

impl GpSpiTransfer {
    /// What the master reads, `answer` being the board's: its own MOSI (matrix signal `mosi`) in full
    /// duplex, where the matrix or a wire takes that to its MISO, or the level of a line that the
    /// chip itself holds.
    pub fn heard(&self, gpio: &crate::Gpio, miso: u32, mosi: u32, answer: Vec<u8>) -> Vec<u8> {
        if self.rx_len == 0 || !self.single_miso { return answer; }
        if self.full_duplex && self.mosi && gpio.loops(miso, mosi) { return self.tx[self.pre_len.min(self.tx.len())..].to_vec(); }
        match gpio.held_line(miso) { Some(level) => vec![if level { 0xff } else { 0 }; self.rx_len], None => answer }
    }
}

/// General-purpose SPI master as the Arduino HAL / IDF `spi_master` use it. The CPU fills
/// W0..W15 (or, with `DMA_CONF.DMA_TX_ENA`, points a GDMA out-channel at the data), sets the phase
/// enables and lengths, writes CMD.UPDATE then CMD.USR, and waits for the transfer. The chip bus
/// supplies any DMA data, asks its board for the MISO response, then finishes the transfer.
#[derive(emu_snap::Snap)]
pub struct GpSpi { pub regs: RegRam, pub w: [u32; 16], pub int_raw: u32, pub int_ena: u32, pub transfers: u64, pub log: bool,
                   /// bit length of a MOSI phase that DMA must supply, until the bus completes it
                   pub dma_tx_pending: Option<u32>, pending: Option<GpSpiTransfer> }
impl Default for GpSpi { fn default() -> Self { Self::new() } }

impl GpSpi {
    pub fn new() -> Self { GpSpi { regs: RegRam::new(), w: [0; 16], int_raw: 0, int_ena: 0, transfers: 0, log: false, dma_tx_pending: None, pending: None } }
    pub fn irq(&self) -> bool { self.int_raw & self.int_ena != 0 }
    pub fn read(&self, off: u32) -> u32 {
        match off {
            0x00 => (self.regs.read(0) & !((1 << 23) | (1 << 24)))
                | if self.pending.is_some() { 1 << 24 } else { 0 }, // USR stays busy until completion
            0x34 => self.int_ena, 0x3c => self.int_raw, 0x40 => self.int_raw & self.int_ena,
            0x98..=0xd4 => self.w[((off - 0x98) / 4) as usize],
            0xf0 => 0x2101_0100,
            _ => self.regs.fallback_read(off),
        }
    }
    pub fn write(&mut self, off: u32, v: u32) {
        match off {
            0x00 => { self.regs.write(0, v & !((1 << 23) | (1 << 24))); if v & (1 << 24) != 0 && self.pending.is_none() { self.transfer(); } }
            0x34 => self.int_ena = v, 0x38 => self.int_raw &= !v,
            // the C3 has no DMA_INT_SET: its driver sets and clears a raw bit in DMA_INT_RAW itself
            // (`spi_ll_set_int_stat`, `spi_ll_clear_int_stat`); the other chips' never write it
            0x3c => self.int_raw = v & 0x1f_ffff,
            // SPI_DMA_INT_SET: software sets raw bits — IDF's spi_hal_init sets TRANS_DONE so that the
            // master's ISR runs for the first queued transaction (spi_ll_set_int_stat)
            0x44 => self.int_raw |= v,
            0x98..=0xd4 => self.w[((off - 0x98) / 4) as usize] = v,
            _ => self.regs.fallback_write(off, v),
        }
    }
    fn transfer(&mut self) {
        let user = self.regs.read(0x10); let user1 = self.regs.read(0x14); let user2 = self.regs.read(0x18);
        let data_bits = (self.regs.read(0x1c) & 0x3ffff) + 1;
        self.dma_tx_pending = None;
        let mut tx = Vec::new();
        if user & (1 << 31) != 0 {                                        // command phase, LSB byte first
            let n = (((user2 >> 28) & 0xf) + 1).div_ceil(8); let c = user2 & 0xffff;
            for i in 0..n { tx.push((c >> (8 * i)) as u8); }
        }
        if user & (1 << 30) != 0 {                                        // address phase, MSB first from the top of ADDR
            let bits = (user1 >> 27) + 1; let n = bits.div_ceil(8); let a = self.regs.read(0x04);
            for i in 0..n { tx.push((a >> (24 - 8 * i)) as u8); }
        }
        let pre_len = tx.len();
        let dummy_bits = if user & (1 << 29) != 0 { ((user1 & 0xff) + 1) as usize } else { 0 };
        let mut data_len = 0;
        if user & (1 << 27) != 0 {                                        // MOSI data phase from W0.. (or W8.. with HIGHPART)
            let n = data_bits.div_ceil(8) as usize;
            data_len = n;
            if self.regs.read(0x30) & (1 << 28) != 0 {                    // DMA_TX_ENA: the bus fetches the data through GDMA
                self.dma_tx_pending = Some(data_bits);
                if self.log { eprintln!("[spi2] transfer {} header bytes, {} data bits by DMA", tx.len(), data_bits); }
            } else {
                let base = if user & (1 << 25) != 0 { 8 } else { 0 };
                for i in 0..n.min((16 - base) * 4) { tx.push((self.w[base + i / 4] >> (8 * (i % 4))) as u8); }
            }
        }
        let rx_len = if user & (1 << 28) != 0 { data_bits.div_ceil(8) as usize } else { 0 };
        let rx_word_base = if user & (1 << 24) != 0 { 8 } else { 0 };
        self.pending = Some(GpSpiTransfer { tx, rx_len, pre_len, dummy_bits, data_bits: data_bits as usize, mosi: user & (1 << 27) != 0, full_duplex: user & 1 != 0, single_miso: user & (1 << 17) == 0 && self.regs.read(0x08) & (7 << 14) == 0, cs_keep: self.regs.read(0x20) & (1 << 30) != 0, dma_rx: self.regs.read(0x30) & (1 << 27) != 0, data_len, rx_word_base });
    }

    pub fn has_pending_transfer(&self) -> bool { self.pending.is_some() }

    // ---- segmented configure transfer (SCT, ESP32-S3 TRM "Configurable Segmented Transfer")
    /// The registers a CONF phase may load, in the order of its bitmap: ADDR, CTRL, CLOCK, USER,
    /// USER1, USER2, MS_DLEN, MISC, DIN_MODE, DIN_NUM, DOUT_MODE, DMA_CONF, DMA_INT_ENA, DMA_INT_CLR.
    pub const SCT_REGS: [u32; 14] = [0x04, 0x08, 0x0c, 0x10, 0x14, 0x18, 0x1c, 0x20, 0x24, 0x28, 0x2c, 0x30, 0x34, 0x38];
    /// SLAVE.USR_CONF with DMA_CONF.DMA_TX_ENA: the transfer starts with a CONF phase read from
    /// the DMA stream, and every segment whose USER.USR_CONF_NXT is set is followed by another.
    pub fn sct_enabled(&self) -> bool { self.regs.read(0xe0) & (1 << 28) != 0 && self.regs.read(0x30) & (1 << 28) != 0 }
    /// SLAVE.DMA_SEG_MAGIC_VALUE: the top nibble every CONF buffer must start with.
    pub fn sct_magic(&self) -> u32 { (self.regs.read(0xe0) >> 22) & 0xf }
    /// The segment just configured continues the transfer with another CONF phase.
    pub fn sct_next(&self) -> bool { self.regs.read(0x10) & (1 << 15) != 0 }
    /// Start the data phases of one segment from the registers as they are now (what CMD.USR does).
    pub fn start_segment(&mut self) { self.pending = None; self.transfer(); }

    /// S3 SPI_CLOCK, SPI_USER and SPI_CTRL wire clocks at the SPI source frequency.
    /// Normal SDR command/address/data phases only; this is a wire-time floor,
    /// without DMA setup, memory contention, CS setup/hold or source-clock changes.
    pub fn wire_source_cycles(&self) -> u64 {
        let user = self.regs.read(0x10);
        let ctrl = self.regs.read(0x08);
        let clock = self.regs.read(0x0c);
        let divider = if clock & (1 << 31) != 0 { 1 } else {
            (((clock >> 18) & 15) + 1) * (((clock >> 12) & 63) + 1)
        };
        let lanes = |oct, quad, dual| if oct { 8u64 } else if quad { 4 } else if dual { 2 } else { 1 };
        let mut clocks = 0;
        if user & (1 << 31) != 0 {
            clocks += u64::from(((self.regs.read(0x18) >> 28) & 15) + 1)
                .div_ceil(lanes(ctrl & (1 << 10) != 0, ctrl & (1 << 9) != 0, ctrl & (1 << 8) != 0));
        }
        if user & (1 << 30) != 0 {
            clocks += u64::from((self.regs.read(0x14) >> 27) + 1)
                .div_ceil(lanes(ctrl & (1 << 7) != 0, ctrl & (1 << 6) != 0, ctrl & (1 << 5) != 0));
        }
        if user & (1 << 29) != 0 { clocks += u64::from((self.regs.read(0x14) & 255) + 1); }
        let data_bits = u64::from((self.regs.read(0x1c) & 0x3ffff) + 1);
        let mosi = if user & (1 << 27) != 0 {
            data_bits.div_ceil(lanes(user & (1 << 14) != 0, user & (1 << 13) != 0, user & (1 << 12) != 0))
        } else { 0 };
        let miso = if user & (1 << 28) != 0 {
            data_bits.div_ceil(lanes(ctrl & (1 << 16) != 0, ctrl & (1 << 15) != 0, ctrl & (1 << 14) != 0))
        } else { 0 };
        // DOUTDIN overlaps the data phases; otherwise MOSI precedes MISO.
        clocks += if user & 1 != 0 { mosi.max(miso) } else { mosi + miso };
        (clocks * u64::from(divider)).max(1)
    }

    pub fn take_transfer(&mut self) -> Option<GpSpiTransfer> {
        if self.dma_tx_pending.is_some() {
            return None;
        }
        self.pending.take()
    }

    /// Cancel a transfer that the chip bus could not complete.
    pub fn abort_transfer(&mut self) {
        self.dma_tx_pending = None;
        self.pending = None;
    }

    /// Finish a transaction whose DMA source faulted. Hardware still completes the SPI command,
    /// allowing the driver to observe both TRANS_DONE and the GDMA descriptor error.
    pub fn fail_dma_tx(&mut self) {
        self.abort_transfer();
        self.int_raw |= 1 << 12;
    }

    /// DMA_TX_ENA with no GDMA out-link to read (none bound, or the one bound spent): the data
    /// phase underflows. It still runs and the transaction completes — IDF's spi_master leaves
    /// DMA_TX_ENA set after its first transmit and starts no out-link for a full-duplex read
    /// without a transmit buffer (esp_driver_spi spi_master.c `s_spi_dma_prepare_data`), and
    /// clients rely on such reads (Seeed's sscma_client `client_io_spi_available`). The TRM's
    /// note on OUTFIFO_EMPTY_ERR says the master stops; an S3 whose DMA fell behind completed and
    /// raised DMA_INT_RAW.OUTFIFO_EMPTY_ERR, bit 1 (`underflow`). That it does so here too, shifting
    /// out zeros, is a guess.
    pub fn starve_dma_tx(&mut self) {
        let Some(bits) = self.dma_tx_pending else { return };
        self.complete_dma_tx(&vec![0; (bits as usize).div_ceil(8)]);
        self.int_raw |= 1 << 1;
    }

    /// What the S3 sends of `data` when its DMA delivers the first `fed` bytes in time and the rest
    /// late: those bytes, three zeros, then one byte over and over to the end of the transfer, the
    /// third of the last word that came. The late data never goes out. The transaction ends on time
    /// with TRANS_DONE; only OUTFIFO_EMPTY_ERR tells.
    ///
    /// Measured on an ESP32-S3R8 (SPI2, one data line, 40 MHz) with SPI3 as a slave on the same pads:
    /// https://github.com/exa-pub/microstation/issues/86. There were one to four zeros, mostly three.
    pub fn underflow(data: &mut [u8], fed: usize) {
        if fed < 4 || fed >= data.len() { return; }
        let stuck = data[fed - 2];
        let late = &mut data[fed..];
        let zeros = late.len().min(3);
        late[..zeros].fill(0);
        late[zeros..].fill(stuck);
    }

    /// The bus delivered the DMA data phase.
    pub fn complete_dma_tx(&mut self, data: &[u8]) {
        self.dma_tx_pending = None;
        if let Some(transfer) = self.pending.as_mut() {
            transfer.tx.extend_from_slice(&data[..data.len().min(transfer.data_len)]);
        }
        if self.log { eprintln!("[spi2] dma data {} bytes: {:02x?}", data.len(), &data[..data.len().min(16)]); }
    }

    /// Complete a transfer with the board's MISO response.
    pub fn finish_transfer(&mut self, transfer: GpSpiTransfer, rx: &[u8]) {
        if transfer.rx_len != 0 {
            for k in transfer.rx_word_base..16 { self.w[k] = 0xffff_ffff; }
            let capacity = (16 - transfer.rx_word_base) * 4;
            for i in 0..transfer.rx_len.min(capacity) {
                let b = rx.get(i).copied().unwrap_or(0xff);
                let word = transfer.rx_word_base + i / 4;
                let shift = 8 * (i % 4);
                self.w[word] = (self.w[word] & !(0xff << shift)) | ((b as u32) << shift);
            }
        }
        if self.log { eprintln!("[spi2] transfer tx={} rx={}: {:02x?}", transfer.tx.len(), transfer.rx_len, &transfer.tx[..transfer.tx.len().min(16)]); }
        self.transfers += 1;
        self.int_raw |= 1 << 12;                                          // TRANS_DONE
    }
}

impl Device for GpSpi {
    fn read(&mut self, off: u32) -> u32 { GpSpi::read(self, off) }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { GpSpi::write(self, off, v); WriteEffect::NONE }
    fn irq_sources(&self) -> u64 { self.irq() as u64 }
    fn debug(&mut self, on: bool) { self.log = on; }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// IDF spi_hal_init: enable TRANS_DONE (DMA_INT_ENA), then set it (DMA_INT_SET) so that the
    /// master's ISR runs and starts the first queued transaction.
    #[test]
    fn int_set_raises_trans_done_for_the_first_queued_transaction() {
        let mut spi = GpSpi::new();
        spi.write(0x34, 1 << 12);
        assert!(!spi.irq());
        spi.write(0x44, 1 << 12);
        assert!(spi.irq());
        assert_eq!(spi.read(0x40), 1 << 12);
        spi.write(0x38, 1 << 12);
        assert!(!spi.irq());
    }

    #[test]
    fn wire_time_uses_read_lanes_and_duplex_phase_order() {
        let mut spi = GpSpi::new();
        spi.write(0x0c, 1 << 31);
        spi.write(0x1c, 31);
        for (user, ctrl, expected) in [
            ((1 << 28) | (1 << 13), 0, 32), // FWRITE must not shorten MISO
            (1 << 28, 1 << 15, 8),
            (1 << 28, 1 << 14, 16),
            ((1 << 27) | (1 << 28), 0, 64), // sequential half duplex
            ((1 << 27) | (1 << 28) | 1, 0, 32), // concurrent full duplex
            ((1 << 27) | (1 << 28) | (1 << 13), 1 << 14, 24),
        ] {
            spi.write(0x10, user);
            spi.write(0x08, ctrl);
            assert_eq!(spi.wire_source_cycles(), expected, "USER={user:#x} CTRL={ctrl:#x}");
        }
    }

    #[test]
    fn wire_time_uses_divider_and_quad_data_lanes() {
        let mut spi = GpSpi::new();
        spi.write(0x0c, 1 << 12); // 80 MHz / 2
        spi.write(0x10, (1 << 31) | (1 << 30) | (1 << 27) | (1 << 13));
        spi.write(0x18, 7 << 28); // eight command bits
        spi.write(0x14, 23 << 27); // 24 address bits, still single lane
        spi.write(0x1c, 32768 * 8 - 1);
        assert_eq!(spi.wire_source_cycles(), (8 + 24 + 32768 * 2) * 2);
        spi.write(0x00, 1 << 24);
        assert_ne!(spi.read(0) & (1 << 24), 0);
        let transfer = spi.take_transfer().unwrap();
        spi.finish_transfer(transfer, &[]);
        assert_eq!(spi.read(0) & (1 << 24), 0);
    }

    #[test]
    fn splits_phases_and_writes_the_board_response_to_miso_words() {
        let mut spi = GpSpi::new();
        let user = (1 << 31) | (1 << 30) | (1 << 28) | (1 << 27) | (1 << 24);
        spi.write(0x10, user);
        spi.write(0x14, 23 << 27);
        spi.write(0x18, (7 << 28) | 0x02);
        spi.write(0x04, 0x0400_0000);
        spi.write(0x1c, 23);
        spi.write(0x20, 0x3e);
        spi.write(0x98, 0x4433_2211);

        spi.write(0x00, 1 << 24);
        let transfer = spi.take_transfer().expect("USR must issue one board transaction");
        assert_eq!(transfer.tx, [0x02, 0x04, 0x00, 0x00, 0x11, 0x22, 0x33]);
        assert_eq!(transfer.rx_len, 3);
        assert_eq!(spi.transfers, 0);

        spi.finish_transfer(transfer, &[0xa5, 0x5a]);
        assert_eq!(spi.w[8], 0xffff_5aa5);
        assert_ne!(spi.int_raw & (1 << 12), 0);
        assert_eq!(spi.transfers, 1);
    }

    #[test]
    fn dma_transfer_is_not_visible_until_the_bus_supplies_its_data() {
        let mut spi = GpSpi::new();
        spi.write(0x30, 1 << 28);
        spi.write(0x10, 1 << 27);
        spi.write(0x1c, 15);
        spi.write(0x00, 1 << 24);

        assert!(spi.take_transfer().is_none());
        spi.complete_dma_tx(&[0x12, 0x34]);
        let transfer = spi.take_transfer().expect("DMA completion makes the transfer visible");
        assert_eq!(transfer.tx, [0x12, 0x34]);
        spi.finish_transfer(transfer, &[]);
        assert_eq!(spi.transfers, 1);
    }

    #[test]
    fn cpu_transfer_requires_aborting_an_active_dma_wait() {
        let mut spi = GpSpi::new();
        spi.write(0x30, 1 << 28);
        spi.write(0x10, 1 << 27);
        spi.write(0x1c, 7);
        spi.write(0x00, 1 << 24);
        assert!(spi.take_transfer().is_none());

        spi.abort_transfer();
        spi.write(0x30, 0);
        spi.write(0x98, 0x5a);
        spi.write(0x00, 1 << 24);

        let transfer = spi.take_transfer().expect("CPU transaction may start after abort");
        assert_eq!(transfer.tx, [0x5a]);
    }
}

#[cfg(test)]
mod busy_rewrite_tests {
    use super::*;
    #[test]
    fn command_read_modify_write_preserves_pending_transfer() {
        let mut spi = GpSpi::new();
        spi.write(0x10, 1 << 27);
        spi.write(0x1c, 7);
        spi.write(0x98, 0x42);
        spi.write(0, 1 << 24);
        spi.write(0x98, 0x99);
        spi.write(0, spi.read(0));
        assert_eq!(spi.take_transfer().unwrap().tx, [0x42]);
    }
}

#[cfg(test)]
mod underflow_tests {
    use super::*;
    /// Two captures of an ESP32-S3R8 (microstation#86).
    #[test]
    fn a_late_dma_repeats_a_byte_of_the_last_word() {
        for (mut data, sent) in [([0x10, 0x82, 0x10, 0x82, 0x10, 0x82, 0x10, 0x82, 0x10, 0x82, 0x10, 0x82, 0x10, 0x82], [0x10, 0x82, 0x10, 0x82, 0x10, 0x82, 0x10, 0x82, 0, 0, 0, 0x10, 0x10, 0x10]),
                                 ([0xf7, 0xbe, 0xf7, 0xbe, 0xf7, 0xbe, 0x10, 0x82, 0x10, 0x82, 0x7b, 0xcf, 0x7b, 0xcf], [0xf7, 0xbe, 0xf7, 0xbe, 0xf7, 0xbe, 0x10, 0x82, 0, 0, 0, 0x10, 0x10, 0x10])] {
            GpSpi::underflow(&mut data, 8);
            assert_eq!(data, sent);
        }
    }
    #[test]
    fn data_that_came_in_time_stays() {
        let mut data = [1, 2, 3, 4];
        GpSpi::underflow(&mut data, 4);
        assert_eq!(data, [1, 2, 3, 4]);
    }
}

#[cfg(test)]
mod octal_timing_tests {
    use super::*;
    #[test]
    fn octal_data_uses_eight_lanes() {
        for read in [false, true] {
            let mut spi = GpSpi::new();
            spi.write(0x0c, 1 << 31);
            spi.write(0x10, if read { 1 << 28 } else { (1 << 27) | (1 << 14) });
            spi.write(0x08, if read { 1 << 16 } else { 0 });
            spi.write(0x1c, 64 - 1);
            assert_eq!(spi.wire_source_cycles(), 8);
        }
    }

    /// The S3's SPI2: MOSI (FSPID, 103) out on pad 4, MISO (FSPIQ, 102) in from pad 5, a wire between.
    #[test]
    fn a_spi_master_hears_itself_over_a_wire_and_a_line_the_chip_holds() {
        let (miso, mosi, answer) = (102, 103, vec![0xff, 0xff]);
        let mut transfer = GpSpiTransfer { tx: vec![0x9f, 0x12, 0x34], pre_len: 1, rx_len: 2, mosi: true, full_duplex: true, single_miso: true, dummy_bits: 0, data_bits: 16, cs_keep: false, dma_rx: false, data_len: 2, rx_word_base: 0 };
        let mut gpio = crate::Gpio::new();
        gpio.write(0x154 + 4 * miso, 5 | 1 << 7);
        gpio.write(0x554 + 4 * 4, mosi);
        gpio.write(0x24, 1 << 4);
        assert_eq!(transfer.heard(&gpio, miso, mosi, answer.clone()), answer, "the board answers");
        gpio.set_board_wires(vec![1 << 4 | 1 << 5]);
        assert_eq!(transfer.heard(&gpio, miso, mosi, answer.clone()), [0x12, 0x34], "over the wire");
        // pad 4 is a plain output now, low and then high
        gpio.write(0x554 + 4 * 4, 256);
        assert_eq!(transfer.heard(&gpio, miso, mosi, answer.clone()), [0, 0]);
        // a read on the MOSI line, as M5GFX asks a panel for its ID
        transfer.single_miso = false;
        assert_eq!(transfer.heard(&gpio, miso, mosi, answer.clone()), answer);
        transfer.single_miso = true;
        gpio.write(0x8, 1 << 4);
        assert_eq!(transfer.heard(&gpio, miso, mosi, vec![0, 0]), [0xff, 0xff]);
    }
}
