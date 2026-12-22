//! WiFi on the C5: the MAC answers as the C6's does (`esp32c6::wifi::WifiMac`; the C5's library
//! reports `HAL_MAC_ESP32AX_752MP`, the C6's `ESP32AX_761`, and the C5 image drives the same
//! `hal_init` handshake at +0xDDC, so the C6's register map is taken over, a guess beyond what
//! the boot exercises). Frames move between the guest's descriptors in HP SRAM and the world's
//! air (`world::wifi::Station`), as on the C6: TX complete when the exchange on the air is over, RX one frame in flight,
//! behind the C6's 92-byte receive control header.
//!
//! Where the C5's library was read instead (ESP-IDF's `libpp`/`libphy`):
//! - the 64-byte receive header of MAC version 3 (`esp_wifi_rxctrl_t` in ESP-IDF's
//!   `esp_wifi_he_types.h`);
//! - the transmit result word at 0x600A_5514 - 120 × queue (`hal_mac_get_txq_complete`);
//! - the PLCP1 word's format bits 26:25 (1 HT, 2 HE, 3 VHT; `mac_tx_set_plcp1`);
//! - the HT Control field of a +HTC frame, which the MAC inserts after QoS Control (the
//!   descriptor's frame has none; the C6's has it);
//! - the channel the radio is on: the carrier frequency `phy_nrx_freq_set` (libphy) writes as
//!   round((2^31 - 1) / f / 8) into 0x600A_7848 at every channel change, 2.4 and 5 GHz
//!   (`rf_channel`). ESP-IDF v5.5's `tcp_upload` associates in HE20 on channel 36.
use crate::bus::SocBus;
use riscv_rv32::bus::Bus;
use world::{Air, RxMeta, RxView, TxVector};

impl SocBus {
    fn now_us(&self) -> u64 { self.cycles / (crate::periph::CPU_HZ / 1_000_000) }

    /// The channel the radio is on, from the carrier frequency the PHY gave the baseband:
    /// `phy_nrx_freq_set` (libphy `phy_chip_set_chan` -> `phy_set_channel_rfpll_freq` ->
    /// `phy_freq_set_reg`, ESP-IDF v5.5) writes round((2^31 - 1) / f_MHz / 8) into 0x600A_7848
    /// bits 23:0 (and 23 + the 5 GHz flag into bits 28:24) at every channel change, the scan's
    /// included. Before the first one (zero or a reset value below 2.4 GHz) there is none.
    fn rf_channel(&self) -> Option<u8> {
        let v = self.periph.misc.generic.get(&0xa7).map_or(0, |b| b.read(0x848)) & 0xff_ffff;
        if v == 0 { return None; }
        let mhz = (0x7fff_ffff as f64 / (8.0 * v as f64)).round();
        match mhz as u32 {
            2482..=2486 => Some(14),
            2410..=2474 => Some(((mhz - 2407.0) / 5.0).round() as u8),
            5150..=5900 => Some(((mhz - 5000.0) / 5.0).round() as u8),
            _ => None,
        }
    }

    pub(crate) fn wifi_step(&mut self) {
        if !self.periph.wifi_mac.tx_pending.is_empty() { self.wifi_tx_step(); }
        if !self.periph.wifi_mac.tx_completing.is_empty() { self.wifi_tx_complete(); }
        if self.periph.wifi_mac.air.has_ap() {
            if let Some(ch) = self.rf_channel() {
                if self.periph.wifi_mac.air.tuned_channel() != Some(ch) { self.periph.wifi_mac.air.tuned(ch, true); }
            }
            self.wifi_air_step();
            let now_us = self.now_us();
            self.periph.wifi_mac.air.advance_to(now_us);
        }
    }

    fn wifi_tx_step(&mut self) {
        let now_us = self.now_us();
        for (queue, low) in std::mem::take(&mut self.periph.wifi_mac.tx_pending) {
            let desc = self.periph.wifi_mac.addr(low);
            let (dw0, pkt) = (self.peek32(desc), self.peek32(desc.wrapping_add(4)));
            const TX_HEADER: usize = 8;
            let packet = self.peek_bytes(pkt, ((dw0 >> 14) & 0x3fff) as usize).unwrap_or_default();
            let len = packet.get(..4).map_or(0, |w| ((u32::from_le_bytes(w.try_into().unwrap()) & 0x3fff) as usize).saturating_sub(4));   // the FCS, which the MAC writes, is counted
            let mut frame = packet.get(TX_HEADER..TX_HEADER + len).unwrap_or_default().to_vec();
            // MAC version 3 inserts the HT Control field of a +HTC frame itself
            world::wifi::insert_ht_control(&mut frame);
            if self.periph.wifi_mac.log || self.debug.has("wifi-frames") { eprintln!("[wifi] TX queue {} desc {:#010x} {}", queue, desc, world::wifi::describe(&frame)); }
            // the rate the library chose: the queue's PLCP1 word (`mac_tx_set_plcp1`, 0x600A_54B0 - 120 × queue)
            let plcp1 = self.periph.misc.generic.get(&0xa5).map_or(0, |b| b.read(0x4b0 - 120 * queue as u32));
            let phy = esp_soc::rx_ctrl::tx_phy(plcp1, esp_soc::rx_ctrl::RateCodes::He);
            let mac = &mut self.periph.wifi_mac;
            let out = mac.air.station_tx(&frame, TxVector { phy }, now_us);
            // the queue completes when its exchange (contention, airtime, SIFS, ACK) is over
            mac.tx_completing.push((out.done_at_us, queue, out));
        }
    }

    /// Complete the transmissions whose exchange is over.
    fn wifi_tx_complete(&mut self) {
        let now_us = self.now_us();
        let mut i = 0;
        while i < self.periph.wifi_mac.tx_completing.len() {
            if self.periph.wifi_mac.tx_completing[i].0 > now_us { i += 1; continue; }
            let (_, q, out) = self.periph.wifi_mac.tx_completing.remove(i);
            // the result word `hal_mac_get_txq_complete` (libpp hal_mac_tx.o) reads at
            // 0x600A5514 - 120 * queue, in a block no device here claims: bits 15:12 the status that
            // `lmacProcessTxComplete` dispatches on (0 success, 5 ACK timeout, as on the ESP32),
            // bits 23:16 the ACK's SNR (`world::TxOutcome::result_word`)
            let r = 0x514 - 120 * q as u32;
            let block = self.periph.misc.generic.entry(0xa5).or_default();
            let w = block.read(r) & !(0x1ff << 16 | 0xf << 12);
            block.write(r, w | out.result_word());
            self.periph.wifi_mac.tx_done(q);
            self.irq_dirty = true;
        }
    }

    fn wifi_air_step(&mut self) {
        let now_us = self.now_us();
        if self.periph.wifi_mac.air.next_event_us().is_none_or(|t| now_us < t) { return; }
        let busy = { let d = self.periph.wifi_mac.rx_filled_desc; d != 0 && self.peek32(d) & world::wifi::RX_DESC_HAS_DATA != 0 };
        let rx = RxView { free_descriptors: u32::from(!busy), free_bytes: 0, paced: true };
        let Some(ppdu) = self.periph.wifi_mac.air.rx_due(now_us, &rx) else { return };
        let mut accepted = 0u64;
        for (i, frame) in ppdu.mpdus.iter().enumerate() {
            if self.wifi_rx_deliver(frame, &ppdu.meta) { accepted |= 1 << i; }
        }
        self.periph.wifi_mac.air.rx_result(ppdu.id, accepted, now_us);
    }

    fn store(&mut self, addr: u32, data: &[u8]) -> bool {
        data.iter().enumerate().all(|(i, &b)| self.write8(addr.wrapping_add(i as u32), b).is_ok())
    }

    fn wifi_rx_deliver(&mut self, frame: &[u8], meta: &RxMeta) -> bool {
        // The C5's MAC is version 3 (ESP-IDF `SOC_WIFI_MAC_VERSION_NUM`), whose receive header is the
        // 64-byte `esp_wifi_rxctrl_t` of `esp_wifi_he_types.h` (the C6's version 2 has 92 bytes):
        // word 0 RSSI, rate, rxmatch0..3 in bits 28..31; word 2 bit 31 is_group; word 3 timestamp;
        // word 5 noise floor; word 7 primary channel (8 bits); word 9 bits 15:12 the PPDU format;
        // word 14 sig_len (bits 13:0) and dump_len (bits 29:16); word 15 rx_state, 0 = good.
        const RX_CTRL: usize = 64;
        let mac = &self.periph.wifi_mac;
        let log = mac.air.logs_frames();
        if mac.rx_next == 0 { if log { eprintln!("[wifi] RX: no descriptor for {}", world::wifi::describe(frame)); } return false; }
        let desc = mac.addr(mac.rx_next);
        let (dw0, buf, next) = (self.peek32(desc), self.peek32(desc.wrapping_add(4)), self.peek32(desc.wrapping_add(8)));
        let total = RX_CTRL + frame.len() + 4;
        if dw0 & (1 << 31) == 0 || dw0 & (1 << 30) != 0 || ((dw0 & 0x3fff) as usize) < total {
            if log { eprintln!("[wifi] RX: descriptor {desc:#010x} ({dw0:#010x}) cannot take {}", world::wifi::describe(frame)); }
            return false;
        }
        let group = frame.len() >= 5 && frame[4] & 1 == 1;
        let mut words = [0u32; RX_CTRL / 4];
        let format = esp_soc::rx_ctrl::bb_format(meta.phy);
        words[0] = meta.rssi_dbm as u8 as u32 | 1 << 28 | if group { 0 } else { 1 << 29 };
        words[2] = (group as u32) << 31;
        words[3] = meta.timestamp_us as u32;
        words[5] = meta.noise_dbm as u8 as u32;
        words[7] = meta.channel as u32 | (meta.secondary as u32) << 8;
        words[9] = format << 12;
        words[14] = (frame.len() as u32 + 4) & 0x3fff | (frame.len() as u32 & 0x3fff) << 16;
        words[15] = 0;
        let mut b: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        b.extend_from_slice(frame);
        b.extend_from_slice(&world::wifi::fcs(frame).to_le_bytes());
        if !self.store(buf, &b) { return false; }
        let filled = (dw0 & !(0x3fff << 14)) | (total as u32) << 14 | 1 << 30;
        self.store(desc, &filled.to_le_bytes());
        self.periph.wifi_mac.rx_filled(desc, next);
        if log { eprintln!("[wifi] RX -> desc {:#010x} buf {:#010x} {}", desc, buf, world::wifi::describe(frame)); }
        self.irq_dirty = true;
        true
    }
}
