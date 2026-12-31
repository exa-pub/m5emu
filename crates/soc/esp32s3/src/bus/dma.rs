//! GDMA transfer engines and descriptor access.
use super::*;
use std::collections::HashSet;

pub(super) const SPI2_DMA_DESCRIPTOR_STEP_BUDGET: usize = 1024;
/// Maximum descriptor reads in one pump call. This bounds zero-progress rings and crypto
/// allocation (each descriptor carries at most 4095 bytes).
const GDMA_DESCRIPTOR_STEP_BUDGET: usize = 4096;

/// Which end of a memory-to-memory copy faulted.
#[derive(emu_snap::Snap)]
pub(super) enum M2mFault { Source, Destination }

#[derive(Clone, Copy, Debug, Eq, PartialEq, emu_snap::Snap)]
pub enum DmaDescriptorWord {
    Control,
    Buffer,
    Next,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, emu_snap::Snap)]
pub enum DmaDescriptorFault {
    Read { descriptor: u32, word: DmaDescriptorWord, fault: Fault },
    BufferRead { descriptor: u32, address: u32, fault: Fault },
    Writeback { descriptor: u32, fault: Fault },
    NotOwned { descriptor: u32 },
    Cycle { descriptor: u32 },
    StepBudgetExceeded { budget: usize },
    PayloadTooShort { expected: usize, actual: usize },
}

#[derive(emu_snap::Snap)]
pub(super) struct Spi2DmaCompletion {
    pub(super) channel: usize,
    desc: u32,
    buf_pos: u32,
    running: bool,
    eof_desc: Option<u32>,
    raised_interrupts: u32,
    descriptor_writebacks: Vec<(u32, u32)>,
    payload: Vec<u8>,
    /// PSRAM was late: `payload` is what went out (`GpSpi::underflow`)
    underflow: bool,
}


/// What the LCD's async FIFO holds ahead of the pixel clock, bytes: 16 words and the word on the
/// way (ESP-IDF esp_lcd_panel_rgb.c LCD_FIFO_PRESERVE_SIZE_PX).
const LCD_FIFO_BYTES: usize = 17 * 2;

/// Words of an always-out LCD stream moved per step at least: at a 20 MHz pixel clock 25 µs,
/// the most a GDMA interrupt of the stream is late.
const LCD_STREAM_BATCH: u64 = 512;
/// The most bytes of one step the board gets (after a long idle stretch): their start.
const LCD_STREAM_MAX_BYTES: usize = 1 << 21;

/// The words on the LCD's data signals from the bytes GDMA hands it (IDF v5.5.2
/// soc/esp32s3/register/soc/lcd_cam_struct.h, LCD_USER): two bytes a cycle with LCD_2BYTE_EN, the
/// first on D7..D0 unless LCD_BYTE_ORDER; LCD_8BITS_ORDER swaps each pair of bytes, LCD_BIT_ORDER
/// mirrors the lines. It acts on whatever the LCD sends, in i80 and RGB mode alike (TRM v1.8,
/// 29.3.5.1).
fn lcd_words(user: u32, mut bytes: Vec<u8>) -> Vec<u16> {
    let wide = user & (1 << 23) != 0;
    if user & (1 << 19) != 0 { for pair in bytes.chunks_exact_mut(2) { pair.swap(0, 1); } }
    let mut words: Vec<u16> = if wide {
        bytes.chunks(2).map(|c| { let (a, b) = (c[0] as u16, c.get(1).copied().unwrap_or(0) as u16); if user & (1 << 22) != 0 { a << 8 | b } else { b << 8 | a } }).collect()
    } else { bytes.iter().map(|&b| b as u16).collect() };
    if user & (1 << 21) != 0 { for w in &mut words { *w = if wide { w.reverse_bits() } else { (*w as u8).reverse_bits() as u16 }; } }
    words
}

/// `lcd_words` of a frame in RGB mode, as bytes again: D7..D0 first.
fn lcd_lines(user: u32, frame: Vec<u8>) -> Vec<u8> {
    if user & (1 << 19 | 1 << 21 | 1 << 22) == 0 { return frame; }
    let wide = user & (1 << 23) != 0;
    lcd_words(user, frame).iter().flat_map(|w| w.to_le_bytes().into_iter().take(1 + wide as usize)).collect()
}

/// Bound work even when guest descriptors make no progress. Streaming rings are valid: the
/// bound applies to one pump call, not the lifetime of an I2S or LCD channel.
#[derive(emu_snap::Snap)]
struct DescriptorWalk { remaining: usize, budget: usize }
impl DescriptorWalk {
    fn new(budget: usize) -> Self { Self { remaining: budget, budget } }
    fn read(&mut self, bus: &mut SocBus, addr: u32) -> Result<(u32, crate::periph::DmaDesc), DmaDescriptorFault> {
        if self.remaining == 0 { return Err(DmaDescriptorFault::StepBudgetExceeded { budget: self.budget }); }
        self.remaining -= 1;
        bus.try_dma_desc(addr)
    }
}

impl SocBus {
    pub(super) fn complete_spi_dma(&mut self, host: u8) {
        if let Some((deadline, _)) = &self.spi_scheduled[spi_host_index(host)] {
            if self.cycles < *deadline { return; }
            let (_, completion) = self.spi_scheduled[spi_host_index(host)].take().unwrap();
            self.commit_spi_dma(host, completion);
            return;
        }
        if self.periph.gpspi(host).dma_tx_pending.is_none() {
            return;
        }
        let channel = self.periph.gdma.out_channel_for(spi_host_index(host) as u32);
        if channel.is_none() && !self.periph.gdma.out.iter().any(|c| c.peri_sel as usize == spi_host_index(host) && c.desc != 0) {
            // No out-link to read: the data phase underflows and the transaction runs on
            // (`GpSpi::starve_dma_tx`). A stopped channel with a descriptor remains bound and
            // can be restarted.
            if self.periph.gpspi(host).sct_enabled() { self.periph.gpspi(host).fail_dma_tx(); } else { self.periph.gpspi(host).starve_dma_tx(); }
            self.irq_dirty = true;
            return;
        }
        if self.periph.gpspi(host).sct_enabled() { self.spi_sct(host); return; }
        match self.spi_dma_completion(host) {
            Ok(Some(completion)) => {
                if self.spi2_timing {
                    // The time on the wire, from an 80 MHz source (README, Known discrepancies).
                    // Payload is snapshotted at submission; no progressive SRAM reads yet.
                    let cycles = self.periph.gpspi(host).wire_source_cycles() * (crate::periph::CPU_HZ / 80_000_000);
                    self.spi_scheduled[spi_host_index(host)] = Some((self.cycles.saturating_add(cycles), completion));
                    // Collection reads descriptor words through the bus, and one may be another
                    // device's register (mmio-s1 compares only SPI2/GDMA sources; review blocker).
                    self.irq_dirty = true;
                } else {
                    self.commit_spi_dma(host, completion);
                }
            }
            Ok(None) => {}
            Err(fault) => {
                if let Some(channel) = channel {
                    self.fail_spi_dma(host, channel, fault);
                }
            }
        }
    }

    fn commit_spi_dma(&mut self, host: u8, completion: Spi2DmaCompletion) {
        for (descriptor, control) in completion.descriptor_writebacks {
            if let Err(fault) = self.write32_unpriced(descriptor, control) {
                self.fail_spi_dma(host, completion.channel, DmaDescriptorFault::Writeback { descriptor, fault });
                return;
            }
        }
        // Publish only this transfer's effects, not a stale copy of writable registers
        // or interrupt status that software may have cleared while it was on the wire.
        let channel = &mut self.periph.gdma.out[completion.channel];
        channel.desc = completion.desc;
        channel.buf_pos = completion.buf_pos;
        // Descriptor progress publishes as captured, but an OUT_LINK STOP during the
        // wire delay must keep the channel stopped: completion never resurrects it.
        channel.running = channel.running && completion.running;
        if let Some(descriptor) = completion.eof_desc { channel.eof_desc = descriptor; }
        channel.int_raw |= completion.raised_interrupts;
        self.periph.gpspi(host).complete_dma_tx(&completion.payload);
        if completion.underflow { self.periph.gpspi(host).int_raw |= 1 << 1; }          // OUTFIFO_EMPTY_ERR
        self.irq_dirty = true;
    }

    /// `--mutate psram-late`: how many bytes of a transfer that starts at `address` reach the SPI in
    /// time, if PSRAM is late for it. Measured on an ESP32-S3R8 with esp-hal's 16-byte bursts
    /// (microstation#86): 8 bytes from an address 8 past a multiple of 16, up to the burst boundary, in
    /// nearly every case; 64 from a multiple of 16, seldom, while the radio started. It hit 0.1 to 3 %
    /// of the transfers of a repainting screen; every 16th here, so that a run of seconds shows it.
    /// When PSRAM is late is not modelled.
    fn late_psram(&mut self, address: u32) -> Option<usize> {
        if !esp_periph::audit::mutated(esp_periph::audit::Mutation::PsramLate) { return None; }
        if self.lookup(address)?.src as u8 != SRC_PSRAM { return None; }
        self.spi_from_psram = self.spi_from_psram.wrapping_add(1);
        if !self.spi_from_psram.is_multiple_of(16) { return None; }
        Some(match address % 16 { 0 => 64, past => 16 - past as usize })
    }

    fn fail_spi_dma(&mut self, host: u8, channel: usize, fault: DmaDescriptorFault) {
        if self.periph.gpspi(host).log { eprintln!("[spi{host}] DMA descriptor fault: {fault:?}"); }
        self.spi_dma_fault[spi_host_index(host)] = Some(fault);
        let gdma = &mut self.periph.gdma.out[channel];
        gdma.running = false;
        gdma.int_raw |= 1 << 2;                                         // OUT_DSCR_ERR
        self.periph.gpspi(host).fail_dma_tx();
        self.irq_dirty = true;
    }

    pub(super) fn deliver_spi_transfer(&mut self, host: u8) {
        if self.periph.gpspi(host).dma_tx_pending.is_some() {
            return;
        }
        let Some(transfer) = self.periph.gpspi(host).take_transfer() else { return };
        // Chip select and command/data lines are GPIOs. The board must see their preceding edges
        // before it receives the transaction.
        if !self.periph.gpio.changes.is_empty() { self.flush_gpio_changes(); }
        let pins = self.spi_pins[spi_host_index(host)].take();
        let rx = self.spi_board_exchange(host, &transfer, pins);
        // DMA_RX_ENA: the received bytes also go through the host's GDMA in-channel (peripheral
        // 0 for SPI2, 1 for SPI3), the descriptor closed with SUC_EOF when the transaction ends
        if transfer.dma_rx && transfer.rx_len > 0 {
            if let Some(ch) = self.periph.gdma.in_channel_for(spi_host_index(host) as u32) {
                let data: Vec<u8> = (0..transfer.rx_len).map(|i| rx.get(i).copied().unwrap_or(0xff)).collect();
                if self.scatter_dma_in(ch, &data, None, true).is_err() {
                    let r = &mut self.periph.gdma.inp[ch];
                    if r.desc != 0 { r.int_raw |= 1 << 3; }
                    r.running = false;
                }
                self.irq_dirty = true;
            }
        }
        self.periph.gpspi(host).finish_transfer(transfer, &rx);
    }

    /// One GP-SPI2 transaction on the wires: what the board answers.
    fn spi_board_exchange(&mut self, host: u8, transfer: &esp_periph::gpspi::GpSpiTransfer, pins: Option<esp_soc::board::SpiPins>) -> Vec<u8> {
        let answer = self.spi_board_answer(host, transfer, pins);
        // MISO and MOSI: FSPIQ 102 and FSPID 103, SPI3_Q 67 and SPI3_D 68
        let (q, d) = if host == 2 { (102, 103) } else { (67, 68) };
        transfer.heard(&self.periph.gpio, q, d, answer)
    }
    fn spi_board_answer(&mut self, host: u8, transfer: &esp_periph::gpspi::GpSpiTransfer, pins: Option<esp_soc::board::SpiPins>) -> Vec<u8> {
        match pins {
            // the transaction phase by phase, for boards whose devices care about dummy clocks,
            // bit counts or duplex; the default flattens it into `spi_transfer_pins`
            Some(pins) => {
                let pre = transfer.pre_len.min(transfer.tx.len());
                self.board.spi_exchange(&esp_soc::board::SpiTransfer {
                    host, pins, pre: &transfer.tx[..pre], pre_bits: pre * 8, dummy_bits: transfer.dummy_bits,
                    tx: &transfer.tx[pre..], tx_bits: if transfer.mosi { transfer.data_bits.min((transfer.tx.len() - pre) * 8) } else { 0 },
                    rx_bits: if transfer.rx_len > 0 { transfer.data_bits } else { 0 }, full_duplex: transfer.full_duplex, cs_keep: transfer.cs_keep,
                })
            }
            None => self.board.spi_transfer(host, &transfer.tx, transfer.rx_len),
        }
    }

    /// A segmented configure transfer (SCT): the GDMA stream holds, for every segment, a CONF
    /// buffer (a word with the magic nibble and a bitmap of registers, then one word per register
    /// selected) followed by the segment's data. The controller loads the registers, runs the
    /// segment, and goes on while USER.USR_CONF_NXT is set; USR stays busy until the last one.
    /// Segments are delivered to the board at once, as the non-SCT path does.
    fn spi_sct(&mut self, host: u8) {
        self.periph.gpspi(host).abort_transfer();                  // what CMD.USR queued was the CONF phase
        let Some(index) = self.periph.gdma.out_channel_for(spi_host_index(host) as u32) else { self.periph.gpspi(host).fail_dma_tx(); self.irq_dirty = true; return };
        let mut stream = OutStream { ch: self.periph.gdma.out[index], fault: false };
        stream.ch.int_raw = 0;
        let magic = self.periph.gpspi(host).sct_magic();
        let pins = self.spi_pins[spi_host_index(host)].take().or_else(|| self.board.uses_spi_pins().then(|| self.periph.spi_pins(host)));
        if !self.periph.gpio.changes.is_empty() { self.flush_gpio_changes(); }
        let mut segments = 0u32;
        loop {
            let Some(head) = stream.word(self) else { break };
            if head >> 28 != magic { self.periph.gpspi(host).int_raw |= 1 << 10; break; }   // SEG_MAGIC_ERR
            let mut ok = true;
            for (i, &reg) in esp_periph::GpSpi::SCT_REGS.iter().enumerate() {
                if head & (1 << i) == 0 { continue; }
                match stream.word(self) { Some(v) => self.periph.gpspi(host).write(reg, v), None => { ok = false; break; } }
            }
            if !ok { break; }
            self.periph.gpspi(host).start_segment();
            if let Some(bits) = self.periph.gpspi(host).dma_tx_pending {
                let mut data = Vec::new();
                if !stream.bytes(self, (bits as usize).div_ceil(8), &mut data) { self.periph.gpspi(host).abort_transfer(); break; }
                self.periph.gpspi(host).complete_dma_tx(&data);
            }
            let Some(transfer) = self.periph.gpspi(host).take_transfer() else { break };
            let rx = self.spi_board_exchange(host, &transfer, pins);
            self.periph.gpspi(host).finish_transfer(transfer, &rx);
            segments += 1;
            if !self.periph.gpspi(host).sct_next() { break; }
        }
        if stream.fault { stream.ch.running = false; stream.ch.int_raw |= 1 << 2; }      // OUT_DSCR_ERR
        self.periph.gdma.out[index] = stream.ch;
        self.periph.gpspi(host).int_raw |= (1 << 11) | (1 << 12);                                 // SEG_TRANS_DONE, TRANS_DONE
        if self.periph.gpspi(host).log { eprintln!("[spi{host}] segmented transfer: {segments} segments"); }
        self.irq_dirty = true;
    }

    /// Collect one GP-SPI2 data phase and its GDMA completion without partially committing a
    /// malformed descriptor chain.
    fn spi_dma_completion(&mut self, host: u8) -> Result<Option<Spi2DmaCompletion>, DmaDescriptorFault> {
        let Some(bits) = self.periph.gpspi(host).dma_tx_pending else { return Ok(None) };
        let Some(channel_index) = self.periph.gdma.out_channel_for(spi_host_index(host) as u32) else { return Ok(None) };
        let wanted = (bits as usize).div_ceil(8);
        let mut payload = Vec::with_capacity(wanted);
        let mut start = None;
        let mut visited = HashSet::new();
        let mut channel = self.periph.gdma.out[channel_index];
        channel.int_raw = 0; // Accumulate only new completion events.
        let mut descriptor_writebacks = Vec::new();
        let mut walk = DescriptorWalk::new(SPI2_DMA_DESCRIPTOR_STEP_BUDGET);
        while payload.len() < wanted {
            let current = channel;
            if !current.running || current.desc == 0 {
                break;
            }
            let (control, descriptor) = walk.read(self, current.desc)?;
            if !visited.insert(current.desc) {
                return Err(DmaDescriptorFault::Cycle { descriptor: current.desc });
            }
            let length = descriptor.length;
            if !descriptor.owner_dma {
                return Err(DmaDescriptorFault::NotOwned { descriptor: current.desc });
            }
            let (buffer, next, eof) = (descriptor.buf, descriptor.next, descriptor.eof);
            let remaining = length.saturating_sub(current.buf_pos) as usize;
            if remaining != 0 {
                let count = remaining.min(wanted - payload.len());
                let address = buffer.wrapping_add(current.buf_pos);
                start.get_or_insert(address);
                self.append_mapped_bytes(address, count, &mut payload).map_err(|(address, fault)| DmaDescriptorFault::BufferRead {
                    descriptor: current.desc,
                    address,
                    fault,
                })?;
                // A transaction that ends inside a descriptor leaves the rest of it to the next
                // one: M5GFX (Bus_SPI `writeBytes`) links one chain for a whole frame and sends it
                // as several transactions of at most 32 KiB (MS_DLEN's limit) without restarting
                // the out-link, the first of them ending mid-descriptor. The bytes the GDMA has
                // already prefetched into its FIFO stay there for the next transaction (no FIFO
                // depth is modelled).
                channel.buf_pos += count as u32;
                if count < remaining { break; }
            }
            if channel.conf0 & (1 << 2) != 0 {
                let writable = current.desc.checked_add(4).is_some_and(|end| {
                    self.lookup(current.desc).is_some_and(|entry| entry.writable != 0 && end <= entry.hi)
                });
                if !writable {
                    return Err(DmaDescriptorFault::Writeback { descriptor: current.desc, fault: Fault::Prohibited });
                }
                descriptor_writebacks.push((current.desc, control & !(1 << 31)));
            }
            channel.int_raw |= 1 << 0;
            if eof {
                channel.int_raw |= 1 << 1;
                channel.eof_desc = current.desc;
            }
            if next == 0 {
                channel.running = false;
                channel.desc = 0;
                channel.int_raw |= 1 << 3;
            } else {
                channel.desc = next;
                channel.buf_pos = 0;
            }
            if eof {
                break;
            }
            if payload.len() == wanted {
                break;
            }
        }
        if payload.len() != wanted {
            return Err(DmaDescriptorFault::PayloadTooShort { expected: wanted, actual: payload.len() });
        }
        let fed = start.and_then(|address| self.late_psram(address)).filter(|&fed| fed < payload.len());
        if let Some(fed) = fed { esp_periph::GpSpi::underflow(&mut payload, fed); }
        Ok(Some(Spi2DmaCompletion {
            channel: channel_index, desc: channel.desc, buf_pos: channel.buf_pos,
            running: channel.running,
            eof_desc: (channel.int_raw & (1 << 1) != 0).then_some(channel.eof_desc),
            raised_interrupts: channel.int_raw, descriptor_writebacks, payload, underflow: fed.is_some(),
        }))
    }

    /// Append a memory range a mapping at a time. Peripheral and unmapped addresses use the
    /// ordinary byte read so their access semantics and first-fault bookkeeping stay unchanged.
    fn append_mapped_bytes(&mut self, mut address: u32, mut count: usize, out: &mut Vec<u8>) -> Result<(), (u32, Fault)> {
        while count != 0 {
            if !Self::is_periph(address) {
                if let Some(entry) = self.lookup(address) {
                    let take = count.min(entry.hi.wrapping_sub(address) as usize);
                    if take != 0 {
                        let offset = entry.off as usize + address.wrapping_sub(entry.lo) as usize;
                        if let Some(bytes) = self.buf(entry.src as u8).get(offset..offset + take) {
                            out.extend_from_slice(bytes);
                            address = address.wrapping_add(take as u32);
                            count -= take;
                            continue;
                        }
                    }
                }
            }
            match self.read8_unpriced(address) {
                Ok(byte) => out.push(byte),
                Err(fault) => return Err((address, fault)),
            }
            address = address.wrapping_add(1);
            count -= 1;
        }
        Ok(())
    }

    /// Move I2S TX data out of DMA descriptors at the sample rate.
    pub(super) fn dma_i2s_step(&mut self, cycles: u64) {
        self.dma_i2s_one(cycles, 0);
        self.dma_i2s_one(cycles, 1);
        self.dma_i2s_rx(cycles, 0);
        self.dma_i2s_rx(cycles, 1);
    }

    /// I2S RX for controller `which` (GDMA trigger 3 or 4, as for TX): the frames due at the
    /// receive rate come from whatever the board drives on the data input I2SnI_SD_IN
    /// (soc/gpio_sig_map.h: 25 and 30) and go into the IN descriptors, EOF every RXEOF_NUM bytes.
    fn dma_i2s_rx(&mut self, cycles: u64, which: usize) {
        let i2s = if which == 0 { &mut self.periph.i2s0 } else { &mut self.periph.i2s1 };
        let frames = i2s.rx_frames_due(cycles) as usize;
        if frames == 0 { return; }
        let (rate, slots, eof) = (i2s.rx_rate(), i2s.rx_slots(), i2s.rx_eof_bytes());
        let Some(ch) = self.periph.gdma.in_channel_for(if which == 0 { 3 } else { 4 }) else { self.irq_dirty |= i2s.rx_untaken(frames); return };
        let sel = self.periph.gpio.func_in_sel[if which == 0 { 25 } else { 30 }];
        let pin = (sel & 0x80 != 0).then_some((sel & 0x3f) as u8).filter(|&p| p < 49);
        if pin.is_some() { self.i2s_pins(which, false); }
        // a transmitter of the chip on that line: its frames, as they went out
        let looped = [25, 30].iter().any(|&out| self.periph.gpio.loops(if which == 0 { 25 } else { 30 }, out));
        let wire = if looped {
            let queue = &mut self.i2s_line[which];
            (0..frames * slots as usize).map(|_| queue.pop_front().unwrap_or(0)).collect()
        } else { pin.and_then(|pin| self.board.i2s_input(pin, rate, slots, frames)).unwrap_or_else(|| vec![0; frames * slots as usize]) };
        let i2s = if which == 0 { &mut self.periph.i2s0 } else { &mut self.periph.i2s1 };
        let data = i2s.rx_pack(&wire);
        let mut r = self.periph.gdma.inp[ch];
        let taken = r.push(&mut SdmmcMemory(self), &data, eof, false);
        self.periph.gdma.inp[ch] = r;
        let i2s = if which == 0 { &mut self.periph.i2s0 } else { &mut self.periph.i2s1 };
        i2s.rx_taken(data.len(), taken);
        self.irq_dirty = true;
    }

    /// Tell the board which side of controller `which` moves data and which I2S clocks the GPIO
    /// matrix puts on the pins (`esp_soc::board::I2sPins`): I2S0O_BCK_OUT 22, I2S0O_WS_OUT 24,
    /// I2S0I_BCK_OUT 26, I2S0I_WS_OUT 27, I2S1O_BCK_OUT 28, I2S1O_WS_OUT 29, I2S1I_BCK_OUT 31,
    /// I2S1I_WS_OUT 32 ([gpio_sig_map.h](https://github.com/espressif/esp-idf/blob/67c1de1eebe095d554d281952fde63c16ee2dca0/components/soc/esp32s3/include/soc/gpio_sig_map.h#L50-L71)).
    fn i2s_pins(&mut self, which: usize, tx: bool) {
        use esp_soc::board::I2sClockKind::{Bck, Ws};
        const SIGNALS: [(u32, u8, bool, esp_soc::board::I2sClockKind); 8] =
            [(22, 0, true, Bck), (24, 0, true, Ws), (26, 0, false, Bck), (27, 0, false, Ws), (28, 1, true, Bck), (29, 1, true, Ws), (31, 1, false, Bck), (32, 1, false, Ws)];
        let (sel, units) = (&self.periph.gpio.func_out_sel, [&self.periph.i2s0, &self.periph.i2s1]);
        let pins = esp_soc::board::I2sPins::of(which as u8, tx, 49, |p| sel[p as usize] & 0x1ff, &SIGNALS, |u, t| units[u as usize].side(t));
        self.board.i2s_pins(&pins);
    }

    /// Move I2S TX data for controller `which` (0 = I2S0 on GDMA trigger 3, 1 = I2S1 on trigger 4)
    /// and send it (`esp_soc::audio::i2s_transmit`).
    fn dma_i2s_one(&mut self, cycles: u64, which: usize) {
        let (frames, bpf) = { let i2s = if which == 0 { &mut self.periph.i2s0 } else { &mut self.periph.i2s1 }; (i2s.frames_due(cycles), i2s.bytes_per_frame as usize) };
        if frames == 0 || bpf == 0 { return; }
        let Some(ch) = self.periph.gdma.out_channel_for(if which == 0 { 3 } else { 4 }) else { return };
        let mut need = frames as usize * bpf;
        let mut bytes: Vec<u8> = Vec::with_capacity(need);
        let mut walk = DescriptorWalk::new(GDMA_DESCRIPTOR_STEP_BUDGET);
        'transfer: while need > 0 {
            let c = self.periph.gdma.out[ch];
            if !c.running || c.desc == 0 { break; }
            let Ok((_, d)) = walk.read(self, c.desc) else { self.fail_dma_out(ch); break };
            let remaining = d.length.saturating_sub(c.buf_pos) as usize;
            if remaining == 0 {
                // descriptor complete: hand back to software, raise EOF/DONE, advance
                let ch_ref = &mut self.periph.gdma.out[ch];
                if ch_ref.conf0 & (1 << 2) != 0 { let dw0 = self.read32_unpriced(d.addr).unwrap_or(0) & !(1 << 31); let _ = self.write32_unpriced(d.addr, dw0); }   // AUTO_WRBACK: owner -> cpu
                let ch_ref = &mut self.periph.gdma.out[ch];
                self.irq_dirty = true;
                ch_ref.int_raw |= 1 << 0;                                                     // OUT_DONE
                if d.eof { ch_ref.int_raw |= 1 << 1; ch_ref.eof_desc = d.addr; }             // OUT_EOF
                if d.next == 0 { ch_ref.running = false; ch_ref.desc = 0; ch_ref.int_raw |= 1 << 3; break; }   // OUT_TOTAL_EOF
                ch_ref.desc = d.next; ch_ref.buf_pos = 0;
                continue;
            }
            let take = remaining.min(need);
            let start = d.buf.wrapping_add(c.buf_pos);
            for i in 0..take as u32 {
                let Ok(v) = self.read8_unpriced(start.wrapping_add(i)) else { self.fail_dma_out(ch); break 'transfer };
                bytes.push(v);
            }
            self.periph.gdma.out[ch].buf_pos += take as u32;
            need -= take;
        }
        // whole frames: what is on the data output (I2SnO_SD_OUT, 25 and 30) makes the sound of
        // them, and the host takes that as it plays (`take_audio`)
        bytes.truncate(bytes.len() / bpf * bpf);
        let pin = self.periph.gpio.pin_for_signal(if which == 0 { 25 } else { 30 });
        if pin.is_some() { self.i2s_pins(which, true); }
        self.i2s_loop(which, &bytes);
        let i2s = if which == 0 { &mut self.periph.i2s0 } else { &mut self.periph.i2s1 };
        esp_soc::audio::i2s_transmit(i2s, &bytes, pin, &mut *self.board, &mut self.pwm.speaker, self.cycles);
    }

    /// The frames controller `from` sends, for a running receiver whose data input the matrix or a
    /// wire takes them to. The two are taken to share a clock: a frame out is a frame
    /// in, its slots matched by number.
    fn i2s_loop(&mut self, from: usize, bytes: &[u8]) {
        const DATA: [u32; 2] = [25, 30];          // I2SnI_SD_IN and I2SnO_SD_OUT
        for to in 0..2 {
            if !self.periph.gpio.loops(DATA[to], DATA[from]) { continue; }
            let units = [&self.periph.i2s0, &self.periph.i2s1];
            if !units[to].rx_running() { self.i2s_line[to].clear(); continue; }
            let (samples, slots) = units[from].tx_frames(bytes);
            let want = units[to].rx_slots() as usize;
            let queue = &mut self.i2s_line[to];
            for frame in samples.chunks_exact(slots.max(1) as usize) { queue.extend((0..want).map(|n| frame.get(n).copied().unwrap_or(0))); }
            // a receiver slower than the line loses the oldest
            let excess = queue.len().saturating_sub(8192 / want.max(1) * want);
            queue.drain(..excess);
        }
    }

    /// One DMA descriptor as the engines see it, with its first word, or the fault reading it.
    fn try_dma_desc(&mut self, addr: u32) -> Result<(u32, crate::periph::DmaDesc), DmaDescriptorFault> {
        let mut word = |offset, word| self.read32_unpriced(addr.wrapping_add(offset))
            .map_err(|fault| DmaDescriptorFault::Read { descriptor: addr, word, fault });
        let dw0 = word(0, DmaDescriptorWord::Control)?;
        let (buf, next) = (word(4, DmaDescriptorWord::Buffer)?, word(8, DmaDescriptorWord::Next)?);
        Ok((dw0, crate::periph::DmaDesc { addr, size: dw0 & 0xfff, length: (dw0 >> 12) & 0xfff, eof: dw0 & (1 << 30) != 0, owner_dma: dw0 & (1 << 31) != 0, buf, next }))
    }

    fn fail_dma_out(&mut self, ch: usize) {
        self.periph.gdma.out[ch].running = false;
        self.periph.gdma.out[ch].int_raw |= 1 << 2; // OUT_DSCR_ERR
        self.irq_dirty = true;
    }

    fn fail_dma_in(&mut self, ch: usize) {
        self.periph.gdma.inp[ch].running = false;
        self.periph.gdma.inp[ch].int_raw |= 1 << 3; // IN_DSCR_ERR
        self.irq_dirty = true;
    }

    /// Copy `n` guest bytes for the memory-to-memory engine, a word at a time where both ends are aligned.
    pub(super) fn dma_copy(&mut self, src: u32, dst: u32, n: u32) -> Result<(), M2mFault> {
        // EX170: whole mapping runs with one memmove while both ends are plain host-backed memory.
        // Anything else (MMIO, unmapped, read-only destination, forward-overlapping ranges) leaves
        // the rest to the word loop below, which continues from `i` with its own fault position.
        let mut i = self.dma_copy_runs(src, dst, n);
        if i == n { return Ok(()); }
        if (src | dst) & 3 == 0 {
            while i + 4 <= n {
                let v = self.read32_unpriced(src.wrapping_add(i)).map_err(|_| M2mFault::Source)?;
                self.write32_unpriced(dst.wrapping_add(i), v).map_err(|_| M2mFault::Destination)?;
                i += 4;
            }
        }
        while i < n {
            let v = self.read8_unpriced(src.wrapping_add(i)).map_err(|_| M2mFault::Source)?;
            self.write8_unpriced(dst.wrapping_add(i), v).map_err(|_| M2mFault::Destination)?;
            i += 1;
        }
        Ok(())
    }

    /// The plain per-word copy that `dma_copy` must stay indistinguishable from.
    #[cfg(test)]
    pub(super) fn dma_copy_reference(&mut self, src: u32, dst: u32, n: u32) -> Result<(), M2mFault> {
        let mut i = 0u32;
        if (src | dst) & 3 == 0 {
            while i + 4 <= n {
                let v = self.read32_unpriced(src.wrapping_add(i)).map_err(|_| M2mFault::Source)?;
                self.write32_unpriced(dst.wrapping_add(i), v).map_err(|_| M2mFault::Destination)?;
                i += 4;
            }
        }
        while i < n {
            let v = self.read8_unpriced(src.wrapping_add(i)).map_err(|_| M2mFault::Source)?;
            self.write8_unpriced(dst.wrapping_add(i), v).map_err(|_| M2mFault::Destination)?;
            i += 1;
        }
        Ok(())
    }

    /// Copy the leading part of an M2M span a mapping run at a time and return how many bytes were
    /// done. A run is taken only when the word loop would have produced the same bytes: both ends
    /// inside one mapping each, destination writable, and the host ranges either disjoint or with
    /// the destination below the source (where a forward copy equals memmove). Page versions get
    /// exactly the bumps the per-word (aligned) or per-byte writes would have made.
    fn dma_copy_runs(&mut self, src: u32, dst: u32, n: u32) -> u32 {
        let words = (src | dst) & 3 == 0;
        let mut i = 0u32;
        while i < n {
            let (s, d) = (src.wrapping_add(i), dst.wrapping_add(i));
            if Self::is_periph(s) || Self::is_periph(d) { break; }
            let Some(se) = self.lookup(s) else { break };
            let Some(de) = self.lookup(d) else { break };
            if de.writable == 0 { break; }
            let mut take = (n - i).min(se.hi - s).min(de.hi - d);
            // The word loop hands the unaligned tail to byte writes, which bump differently: keep
            // runs word-sized here and let the last 1..3 bytes go through the byte loop below.
            if words { take &= !3; }
            if take == 0 { break; }
            let (so, dof) = (se.off as usize + (s - se.lo) as usize, de.off as usize + (d - de.lo) as usize);
            let len = take as usize;
            if so + len > self.buf(se.src as u8).len() || dof + len > self.buf(de.src as u8).len() { break; }
            if se.src == de.src && dof > so && dof < so + len { break; }      // forward copy would re-read its own output
            let sp = self.buf(se.src as u8).as_ptr();
            let dp = self.buf_mut(de.src as u8).as_mut_ptr();
            // SAFETY: both ranges were bounds-checked against their buffers above; `copy` is memmove.
            unsafe { std::ptr::copy(sp.add(so), dp.add(dof), len); }
            // EX110: the per-word reference path bumps through `write*_access`, which skips a
            // destination no decoded code depends on; the run copy must skip exactly the same.
            if de.code != 0 { self.bump_run(de.vbase, (d - de.lo) as usize, len, words); }
            i += take;
        }
        i
    }

    /// The page-version bumps of `len` bytes written at `off` as aligned words or as single bytes:
    /// one per write on the write's page, and one on the previous page for each write that starts
    /// in the first three bytes of a page (see `bump`).
    fn bump_run(&mut self, vbase: u32, off: usize, len: usize, words: bool) {
        const SHIFT: usize = xtensa_lx7::bus::VPAGE_SHIFT as usize;
        const SIZE: usize = 1 << SHIFT;
        let (mut at, end) = (off, off + len);
        while at < end {
            let page_end = ((at >> SHIFT) + 1) << SHIFT;
            let stop = end.min(page_end);
            let p = vbase as usize + (at >> SHIFT);
            let in_page = at & (SIZE - 1);
            let (writes, early) = if words { ((stop - at) / 4, usize::from(in_page == 0)) }
                                  else { (stop - at, (emu_core::bus::PREV_PAGE_BYTES as usize).saturating_sub(in_page).min(stop - at)) };
            self.page_ver[p] = self.page_ver[p].wrapping_add(writes as u32);
            if early != 0 && p > 0 { self.page_ver[p - 1] = self.page_ver[p - 1].wrapping_add(early as u32); }
            self.touched(p.saturating_sub(1), p);
            at = stop;
        }
    }

    /// Hand a filled or EOF-ended IN descriptor back to the CPU (its length, owner, SUC_EOF) and
    /// move the channel to the next one. False when the write-back faults.
    fn dma_close_in(&mut self, r: &mut crate::periph::GdmaInCh, dw0: u32, next: u32, eof: bool) -> bool {
        let v = (dw0 & !(0xfff << 12) & !(3 << 30)) | (r.buf_pos << 12) | if eof { 1 << 30 } else { 0 };
        if self.write32_unpriced(r.desc, v).is_err() { return false; }
        r.int_raw |= 1 << 0;                                                  // IN_DONE
        if eof { r.int_raw |= 1 << 1; r.eof_desc = r.desc; r.rx_eof_pos = 0; }                  // IN_SUC_EOF
        let closed = std::mem::replace(&mut r.desc, next);
        r.buf_pos = 0;
        if next == 0 { r.list_ended(closed, eof); }
        true
    }

    /// UHCI0's receive side (`periph::UhciRx`): what the attached UART received goes into the
    /// GDMA IN channel of peripheral 2 as it arrives, and the packet ends with SUC_EOF once the
    /// line has been idle for the UART's idle threshold. A descriptor the channel may not fill
    /// (owned by the CPU, or none left) stops the channel with IN_DSCR_ERR and the bytes are lost,
    /// as the UART's FIFO overflows on the chip.
    pub(super) fn uhci_step(&mut self) {
        let u = &self.periph.uhci_rx;
        if u.data.is_empty() && !u.open { return; }
        let Some(ch) = self.periph.gdma.in_channel_for(crate::periph::GDMA_PERI_UHCI0) else {
            let u = &mut self.periph.uhci_rx; u.data.clear(); u.open = false; return;
        };
        let result = if !self.periph.uhci_rx.data.is_empty() {
            let data = std::mem::take(&mut self.periph.uhci_rx.data);
            let u = &mut self.periph.uhci_rx;
            u.last_cycle = self.cycles; u.open = true;
            self.scatter_dma_in(ch, &data, None, false)
        } else if self.cycles.saturating_sub(u.last_cycle) >= u.idle_cycles {
            self.periph.uhci_rx.open = false;
            self.scatter_dma_in(ch, &[], None, true)
        } else { return };
        if result.is_err() {
            let r = &mut self.periph.gdma.inp[ch];
            if r.desc != 0 { r.int_raw |= 1 << 3; }
            r.running = false;
            self.periph.uhci_rx.open = false;
        }
        self.irq_dirty = true;
    }


    /// Memory-to-memory GDMA: a channel pair whose IN side has MEM_TRANS_EN set copies its OUT
    /// descriptor chain into its IN chain — the transaction-based `esp_async_memcpy` of IDF v5.4,
    /// which starts both channels for each copy. The copy lands in one scheduling round, no
    /// transfer timing, and the descriptors are written back the way the engine does it: the IN
    /// side gets each buffer's length, owner back to the CPU and SUC_EOF where the OUT chain's
    /// EOF fell, so the driver's EOF callback finds its transaction through IN_SUC_EOF_DES_ADDR.
    ///
    /// A descriptor the CPU still owns parks that side with its DSCR_ERR raised until software
    /// hands it over, and the copy resumes where it stopped. A fault reading a descriptor,
    /// copying or writing back stops that side with DSCR_ERR and writes nothing more back; so
    /// does an unproductive walk longer than `GDMA_DESCRIPTOR_STEP_BUDGET`. Productive copies
    /// yield at the budget and resume from their descriptor positions on the next pump.
    /// Interrupt inputs are marked for re-evaluation only when a channel's state changed.
    /// The RMT's channels with DMA: symbols into the transmitter's memory as it has room, received
    /// ones out, the end of a reception as the list's end.
    pub(super) fn dma_rmt_step(&mut self) {
        if let Some(room) = self.periph.rmt.dma_room() {
            if let Some(ch) = self.periph.gdma.out_channel_for(crate::periph::GDMA_PERI_RMT) {
                let mut c = self.periph.gdma.out[ch];
                let bytes = c.pull(&mut SdmmcMemory(self), room * 4, false);
                self.periph.gdma.out[ch] = c;
                self.irq_dirty = true;
                self.periph.rmt.dma_symbols(bytes.chunks_exact(4).map(|w| u32::from_le_bytes(w.try_into().unwrap())));
            }
        }
        if let Some((words, end)) = self.periph.rmt.dma_received() {
            if let Some(ch) = self.periph.gdma.in_channel_for(crate::periph::GDMA_PERI_RMT) {
                let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
                let mut c = self.periph.gdma.inp[ch];
                c.push(&mut SdmmcMemory(self), &bytes, 0, end);
                self.periph.gdma.inp[ch] = c;
                self.irq_dirty = true;
            }
        }
    }

    pub(super) fn dma_m2m_step(&mut self) {
        use crate::periph::{GdmaInCh, GdmaOutCh};
        const OUT_DONE: u32 = 1 << 0;
        const OUT_EOF: u32 = 1 << 1;
        const OUT_DSCR_ERR: u32 = 1 << 2;
        const OUT_TOTAL_EOF: u32 = 1 << 3;
        const IN_DSCR_ERR: u32 = 1 << 3;
        const AUTO_WRBACK: u32 = 1 << 2;
        const MEM_TRANS_EN: u32 = 1 << 4;
        let out_state = |c: &GdmaOutCh| (c.int_raw, c.desc, c.buf_pos, c.running, c.eof_desc);
        let in_state = |c: &GdmaInCh| (c.int_raw, c.desc, c.buf_pos, c.running, c.eof_desc);
        for ch in 0..crate::periph::GDMA_CHANNELS {
            let (mut r, mut o) = (self.periph.gdma.inp[ch], self.periph.gdma.out[ch]);
            if !(r.running && o.running && r.conf0 & MEM_TRANS_EN != 0 && r.desc != 0 && o.desc != 0) { continue; }
            let (in_before, out_before) = (in_state(&r), out_state(&o));
            let mut copied = false;
            let mut walk = DescriptorWalk::new(GDMA_DESCRIPTOR_STEP_BUDGET);
            loop {
                // Resume a legal long copy on the next pump instead of faulting at the work budget.
                if walk.remaining < 2 {
                    if !copied { o.int_raw |= OUT_DSCR_ERR; o.running = false; }
                    break;
                }
                let Ok((out_dw0, od)) = walk.read(self, o.desc) else { o.int_raw |= OUT_DSCR_ERR; o.running = false; break };
                if !od.owner_dma { o.int_raw |= OUT_DSCR_ERR; break; }                 // parked until software hands it over
                let remaining = od.length.saturating_sub(o.buf_pos);
                if remaining > 0 || (od.eof && r.desc != 0) {
                    if r.desc == 0 { r.no_descriptor(); break; }
                    let Ok((in_dw0, id)) = walk.read(self, r.desc) else { r.int_raw |= IN_DSCR_ERR; r.running = false; break };
                    if !id.owner_dma || (remaining > 0 && id.size <= r.buf_pos) { r.int_raw |= IN_DSCR_ERR; break; }
                    let n = remaining.min(id.size.saturating_sub(r.buf_pos));
                    if n > 0 {
                        match self.dma_copy(od.buf.wrapping_add(o.buf_pos), id.buf.wrapping_add(r.buf_pos), n) {
                            Ok(()) => {}
                            Err(M2mFault::Source) => { o.int_raw |= OUT_DSCR_ERR; o.running = false; break; }
                            Err(M2mFault::Destination) => { r.int_raw |= IN_DSCR_ERR; r.running = false; break; }
                        }
                        copied = true;
                        o.buf_pos += n;
                        r.buf_pos += n;
                    }
                    let eof_now = o.buf_pos == od.length && od.eof;
                    if (r.buf_pos == id.size || eof_now) && !self.dma_close_in(&mut r, in_dw0, id.next, eof_now) {
                        r.int_raw |= IN_DSCR_ERR; r.running = false; break;
                    }
                    if o.buf_pos < od.length { continue; }                                 // the IN buffer filled first
                }
                if o.conf0 & AUTO_WRBACK != 0 && self.write32_unpriced(od.addr, out_dw0 & !(1 << 31)).is_err() {
                    o.int_raw |= OUT_DSCR_ERR; o.running = false; break;
                }
                o.int_raw |= OUT_DONE;
                if od.eof { o.int_raw |= OUT_EOF; o.eof_desc = od.addr; }
                if od.next == 0 { o.int_raw |= OUT_TOTAL_EOF; o.running = false; o.desc = 0; o.buf_pos = 0; break; }
                o.desc = od.next;
                o.buf_pos = 0;
            }
            let changed = in_state(&r) != in_before || out_state(&o) != out_before;
            self.periph.gdma.inp[ch] = r;
            self.periph.gdma.out[ch] = o;
            self.irq_dirty |= changed;
        }
    }

    /// Sensor VSYNC precedes capture, allowing the driver to arm GDMA during blanking.
    /// CAM_VSYNC_INT bit 2, CAM_START bit 29 and CAM_VS_EOF_EN bit 8:
    /// ESP-IDF v5.5.4 components/soc/esp32s3/register/soc/lcd_cam_reg.h,
    /// unchanged in v4.4.8 components/soc/esp32s3/include/soc/lcd_cam_reg.h.
    pub(super) fn dma_cam_step(&mut self, cycles: u64) {
        if !self.periph.lcd_cam.cam_clock_active() { return; }
        let before = self.periph.lcd_cam.acc;
        if self.periph.lcd_cam.frame_due(cycles) {
            if self.periph.lcd_cam.cam_ctrl() & (1 << 8) != 0 {
                if let Some(ch) = self.periph.gdma.in_channel_for(5) {
                    self.camera_dma_in(ch, &[], None, true);
                }
            }
            let frame = if self.periph.lcd_cam.cam_active() { self.board.camera_frame() } else { None };
            let frame = match self.board.camera_dvp() {
                None => frame,
                Some(dvp) => match (dvp_seen(&self.periph.gpio, &dvp), frame) {
                    (DvpSeen::NoVsync, _) | (_, None) => None,
                    (DvpSeen::NoData, Some((w, h, _))) => Some((w, h, std::sync::Arc::new(Vec::new()))),
                    (DvpSeen::Data(None), f) => f,
                    (DvpSeen::Data(Some(lut)), Some((w, h, f))) => Some((w, h, std::sync::Arc::new(f.iter().map(|&b| lut[b as usize]).collect()))),
                },
            };
            if self.debug.has("camera") {
                let cam = &self.periph.lcd_cam;
                match &frame {
                    Some((w, h, f)) => eprintln!("[camera] VSYNC {}: {w}x{h}, {} bytes; capture {}, GDMA in-channel {:?}; {} bytes of the last frame delivered", cam.frames + 1, f.len(), if cam.running() { "on" } else { "off" }, self.periph.gdma.in_channel_for(5), cam.frame_delivered),
                    None => eprintln!("[camera] VSYNC without a frame (sensor off or not streaming)"),
                }
                for (i, r) in self.periph.gdma.inp.iter().enumerate().filter(|(_, r)| r.peri_sel == 5) {
                    eprintln!("[camera]   GDMA in {i}: running {} desc {:#010x} int_raw {:#x} int_ena {:#x}", r.running, r.desc, r.int_raw, r.int_ena);
                }
            }
            let frame = frame.map(|(_, _, frame)| frame);
            let cam = &mut self.periph.lcd_cam;
            cam.frame_delivered = 0;
            cam.set_cam_frame(frame);
            cam.frame_dropped = false;
            if cam.cam_frame().is_some() {
                cam.int_raw |= 1 << 2;
                cam.frames += 1;
                self.irq_dirty = true;
            }
            return;
        }
        let cam = &mut self.periph.lcd_cam;
        if !cam.running() { return; }
        let Some(frame) = cam.cam_frame().cloned() else { return };
        // Approximate DVP: 5% blanking, then half a period of active pixels.
        let position = |phase: u64| ((phase.saturating_sub(cam.frame_start.saturating_add(cam.frame_cycles / 20)) as u128 * frame.len() as u128 * 2) / cam.frame_cycles.max(1) as u128).min(frame.len() as u128) as usize;
        let end = position(cam.acc);
        // Belt-and-braces: u128 progress is monotonic, so start already cannot exceed end.
        let start = position(before).min(end);
        if start == end { return; }
        // IDF v5.5.4 soc/lcd_cam_reg.h: BIT_ORDER bit 6, 2BYTE_EN bit 24,
        // VH_DE_MODE_EN bit 28, REC_DATA_BYTELEN bits 0..15 (encoded length - 1).
        // These bits also match IDF v4.4.8 soc/lcd_cam_reg.h.
        let ch = self.periph.gdma.in_channel_for(5);
        if cam.cam_ctrl1 & ((1 << 24) | (1 << 28)) != 0 || ch.is_none() {
            if !cam.frame_dropped { cam.dropped += 1; cam.frame_dropped = true; }
            return;
        }
        let eof = (cam.cam_ctrl() & (1 << 8) == 0).then_some((cam.cam_ctrl1 & 0xffff) + 1);
        let reversed;
        let bytes = if cam.cam_ctrl() & (1 << 6) != 0 {
            reversed = frame[start..end].iter().map(|b| b.reverse_bits()).collect::<Vec<_>>();
            &reversed[..]
        } else { &frame[start..end] };
        let n = bytes.len() as u64;
        let ch = ch.unwrap();
        // where the first bytes of a frame land, to show them read back from memory
        let first = (cam.frame_delivered == 0 && self.debug.has("camera")).then(|| {
            let r = self.periph.gdma.inp[ch];
            self.read32_unpriced(r.desc.wrapping_add(4)).ok().map(|buf| buf.wrapping_add(r.buf_pos))
        }).flatten();
        self.camera_dma_in(ch, bytes, eof, false);
        if let Some(addr) = first {
            let mut back = Vec::new();
            let _ = self.append_mapped_bytes(addr, (n as usize).min(8), &mut back);
            eprintln!("[camera] frame data into GDMA channel {ch} at {addr:#010x}, reads back {back:02x?}");
        }
        let cam = &mut self.periph.lcd_cam;
        cam.frame_delivered += n; cam.delivered += n;
    }

    fn camera_dma_in(&mut self, ch: usize, bytes: &[u8], eof: Option<u32>, finish: bool) {
        if self.scatter_dma_in(ch, bytes, eof, finish).is_err() {
            let r = &mut self.periph.gdma.inp[ch];
            if r.desc != 0 { r.int_raw |= 1 << 3; }
            r.running = false;
        }
        self.irq_dirty = true;
    }

    /// LCD RGB output: consume the GDMA out-channel bound to LCD (trigger 5) at the panel's pixel
    /// rate. The LCD engine's async FIFO (17 pixels) is kept full ahead of the pixel clock; a
    /// complete frame goes to the board and raises LCD_VSYNC, then the vertical blanking passes with
    /// the first pixels of the next frame waiting in the FIFO. That is where the RGB driver restarts
    /// the DMA, behind those pixels (`LCD_FIFO_PRESERVE_SIZE_PX`, IDF v5.5 esp_lcd_panel_rgb.c
    /// L917-926): AFIFO_RESET keeps them while the engine runs.
    pub(super) fn dma_lcd_step(&mut self, cycles: u64) {
        if !self.periph.lcd_cam.lcd_running() { return; }
        let (ha, va, bpp, frame_cycles) = self.periph.lcd_cam.lcd_geometry();
        let frame_bytes = (ha * va * bpp) as usize;
        if frame_bytes == 0 { return; }
        const FIFO_BYTES: usize = LCD_FIFO_BYTES;
        let blank_cycles = self.periph.lcd_cam.lcd_blanking(frame_cycles);
        let active_cycles = (frame_cycles - blank_cycles).max(1);
        let cam = &mut self.periph.lcd_cam;
        cam.lcd_acc += cycles;
        let blanked = cam.lcd_acc.min(cam.lcd_blank);
        cam.lcd_acc -= blanked; cam.lcd_blank -= blanked;
        // whole pieces of 512 bytes, or what is left of the frame: never past its end, so that the
        // interrupt is served before the next frame's pixels are asked for
        let left = frame_bytes.saturating_sub(cam.lcd_line.len());
        let due = ((cam.lcd_acc as u128 * frame_bytes as u128 / active_cycles as u128) as usize).min(left);
        if due < 512.min(left) { return; }
        cam.lcd_acc -= ((due as u128 * active_cycles as u128 / frame_bytes as u128) as u64).min(cam.lcd_acc);
        let log = self.periph.lcd_cam.lcd_log;
        // 1) top the FIFO up from DMA so that it holds `due` + lookahead bytes
        if let Some(ch) = self.periph.gdma.out_channel_for(5) {
            let mut want = (due + FIFO_BYTES).saturating_sub(self.periph.lcd_cam.lcd_fifo.len());
            let mut walk = DescriptorWalk::new(GDMA_DESCRIPTOR_STEP_BUDGET);
            while want > 0 {
                let c = self.periph.gdma.out[ch];
                if !c.running || c.desc == 0 { break; }
                let Ok((_, d)) = walk.read(self, c.desc) else { self.fail_dma_out(ch); break };
                let (length, eof, buf, next) = (d.length, d.eof, d.buf, d.next);
                let remaining = length.saturating_sub(c.buf_pos) as usize;
                if remaining == 0 {
                    if log { eprintln!("[lcd] desc {:#010x} done (buf {:#010x} len {} eof {}) -> next {:#010x}", c.desc, buf, length, eof, next); }
                    let ch_ref = &mut self.periph.gdma.out[ch];
                    self.irq_dirty = true;
                    ch_ref.int_raw |= 1 << 0;
                    if eof { ch_ref.int_raw |= 1 << 1; ch_ref.eof_desc = c.desc; }
                    if next == 0 { ch_ref.running = false; ch_ref.desc = 0; ch_ref.int_raw |= 1 << 3; break; }
                    ch_ref.desc = next; ch_ref.buf_pos = 0;
                    continue;
                }
                let take = remaining.min(want);
                let mut bytes = Vec::with_capacity(take);
                if self.append_mapped_bytes(buf.wrapping_add(c.buf_pos), take, &mut bytes).is_err() {
                    self.fail_dma_out(ch); break;
                }
                self.periph.lcd_cam.lcd_fifo.extend(bytes);
                self.periph.gdma.out[ch].buf_pos += take as u32;
                want -= take;
            }
        }
        // 2) the panel consumes `due` bytes from the FIFO
        let n = due.min(self.periph.lcd_cam.lcd_fifo.len());
        for _ in 0..n { let b = self.periph.lcd_cam.lcd_fifo.pop_front().unwrap(); self.periph.lcd_cam.lcd_line.push(b); }
        if self.periph.lcd_cam.lcd_line.len() >= frame_bytes {
            let frame = std::mem::take(&mut self.periph.lcd_cam.lcd_line);
            let user = self.periph.lcd_cam.lcd_user;
            self.board.lcd_frame(ha, va, &lcd_lines(user, frame));
            self.periph.lcd_cam.lcd_blank = blank_cycles;
            self.periph.lcd_cam.lcd_frames += 1;
            self.periph.lcd_cam.int_raw |= 1 << 0;                                    // LCD_VSYNC_INT
            self.irq_dirty = true;
        }
    }

    /// An i80 (Intel 8080) transaction of LCD_CAM, started by LCD_START with RGB mode off
    /// (ESP32-S3 TRM v1.6 §29.4 "LCD_CAM", i80 format; register fields from IDF v5.5
    /// soc/esp32s3/register/soc/lcd_cam_struct.h; how esp_lcd drives them in
    /// esp_lcd/i80/esp_lcd_panel_io_i80.c `lcd_start_transaction`):
    /// - command phase (LCD_CMD): one cycle with LCD_CMD_VALUE[15:0] on the data lines, a second
    ///   with [31:16] when LCD_CMD_2_CYCLE_EN;
    /// - dummy phase (LCD_DUMMY): LCD_DUMMY_CYCLELEN + 1 cycles;
    /// - data phase (LCD_DOUT): from the GDMA out-channel bound to LCD_CAM (trigger 5), until its
    ///   EOF descriptor when LCD_ALWAYS_OUT_EN, else LCD_DOUT_CYCLELEN + 1 cycles. A cycle takes
    ///   one byte, or two with LCD_2BYTE_EN (16 lines, the first byte on D7..D0 unless
    ///   LCD_BYTE_ORDER); LCD_8BITS_ORDER swaps each pair of bytes, LCD_BIT_ORDER mirrors the lines.
    /// D/C idles at LCD_CD_IDLE_EDGE and is inverted in a phase whose LCD_CD_*_SET is set
    /// (`lcd_ll_set_dc_level`). The words reach the board at the start; the transaction ends
    /// (TRANS_DONE) after its cycles at the pixel clock, plus the blank cycles before and after.
    /// Guess: the dummy cycles strobe nothing a panel latches, so the board does not see them.
    pub(super) fn lcd_i80_start(&mut self) {
        self.periph.lcd_cam.i80_start = false;
        let cam = &self.periph.lcd_cam;
        let (user, misc, cmd_val) = (cam.lcd_user, cam.ram.read(0x18), cam.ram.read(0x28));
        let wide = user & (1 << 23) != 0;
        let idle = misc & (1 << 31) != 0;
        let level = |set_bit: u32| idle ^ (misc & (1 << set_bit) != 0);
        let mut cycles = 2u64;                                         // the front and back blank cycles
        let mut phases: Vec<(bool, Vec<u16>)> = Vec::new();
        let lines = |w: u32| if wide { w & 0xffff } else { w & 0xff } as u16;
        if user & (1 << 26) != 0 {
            let mut words = vec![lines(cmd_val)];
            if user & (1 << 31) != 0 { words.push(lines(cmd_val >> 16)); }
            cycles += words.len() as u64;
            phases.push((level(30), words));
        }
        if user & (1 << 25) != 0 { cycles += u64::from((user >> 29) & 3) + 1; }
        // GDMA moves data into the LCD's FIFO as soon as its channel runs, data phase or not:
        // esp_lcd (IDF v6.1 esp_lcd_panel_io_i80.c `lcd_periph_trigger_quick_trans_done_event`)
        // mounts a 4-byte buffer for its dummy-only start and expects the descriptor back.
        let dout = user & (1 << 24) != 0;
        // LCD_ALWAYS_OUT_EN: the data phase runs until LCD_START is cleared or LCD_RESET set (IDF
        // v5.5.2 soc/esp32s3/register/soc/lcd_cam_struct.h L131-134); on a descriptor chain that
        // loops it never ends, so it streams at the pixel clock (`lcd_stream_step`). A chain with
        // an end ends the phase there (esp_lcd and LovyanGFX put EOF on their last descriptor).
        if dout && user & (1 << 13) != 0 && self.lcd_chain_loops() {
            let pins = self.periph.lcd_i80_pins();
            if !phases.is_empty() {
                let views: Vec<esp_soc::board::I80Phase> = phases.iter().map(|(dc, words)| esp_soc::board::I80Phase { dc: *dc, words }).collect();
                self.board.i80_transfer(&esp_soc::board::I80Transfer { pins, width: if wide { 16 } else { 8 }, phases: &views });
            }
            let cam = &mut self.periph.lcd_cam;
            let lead = cycles - 1;                                     // the front blank cycle, command, dummy
            cam.i80_transfers += 1;
            cam.i80_stream = true;
            cam.stream_start = self.cycles + (lead as f64 * crate::periph::CPU_HZ as f64 / cam.pclk_hz().max(1.0)).ceil() as u64;
            cam.stream_words = 0;
            cam.stream_pins = pins;
            if cam.lcd_log { eprintln!("[lcd] i80 always-out data phase on a looping chain: streaming at {:.0} Hz", cam.pclk_hz()); }
            return;
        }
        let limit = if !dout { LCD_FIFO_BYTES } else if user & (1 << 13) != 0 { 1 << 24 } else { ((user & 0x1fff) as usize + 1) * if wide { 2 } else { 1 } };
        let bytes = self.lcd_dma_fetch(limit, !dout);
        if dout {
            let words = lcd_words(user, bytes);
            cycles += words.len() as u64;
            phases.push((level(28), words));
        }
        let pins = self.periph.lcd_i80_pins();
        if self.periph.lcd_cam.lcd_log {
            eprintln!("[lcd] i80 start: {}", phases.iter().map(|(dc, w)| format!("dc={} {} words {:02x?}", *dc as u8, w.len(), &w[..w.len().min(8)])).collect::<Vec<_>>().join(", "));
        }
        let views: Vec<esp_soc::board::I80Phase> = phases.iter().map(|(dc, words)| esp_soc::board::I80Phase { dc: *dc, words }).collect();
        if !views.is_empty() { self.board.i80_transfer(&esp_soc::board::I80Transfer { pins, width: if wide { 16 } else { 8 }, phases: &views }); }
        let cam = &mut self.periph.lcd_cam;
        cam.i80_transfers += 1;
        let duration = (cycles as f64 * crate::periph::CPU_HZ as f64 / cam.pclk_hz().max(1.0)).ceil() as u64;
        cam.i80_until = Some(self.cycles + duration.max(1));
    }

    /// Bytes from the GDMA out-channel bound to LCD_CAM (trigger 5), up to `limit`, completing
    /// each descriptor it empties (owner written back, OUT_DONE, OUT_EOF, OUT_TOTAL_EOF at the
    /// end of the link). With `whole`, a descriptor that does not fit is left for later (the
    /// FIFO is full).
    fn lcd_dma_fetch(&mut self, limit: usize, whole: bool) -> Vec<u8> {
        let mut bytes = Vec::new();
        let Some(ch) = self.periph.gdma.out_channel_for(5).filter(|&ch| self.periph.gdma.out[ch].running) else { return bytes };
        let mut walk = DescriptorWalk::new(GDMA_DESCRIPTOR_STEP_BUDGET);
        self.irq_dirty = true;
        while bytes.len() < limit {
            let c = self.periph.gdma.out[ch];
            if !c.running || c.desc == 0 { break; }
            let Ok((control, d)) = walk.read(self, c.desc) else { self.fail_dma_out(ch); break };
            if c.conf1 & (1 << 12) != 0 && !d.owner_dma { self.fail_dma_out(ch); break; }
            let remaining = d.length.saturating_sub(c.buf_pos) as usize;
            if whole && remaining > limit - bytes.len() { break; }
            let take = remaining.min(limit - bytes.len());
            if self.append_mapped_bytes(d.buf.wrapping_add(c.buf_pos), take, &mut bytes).is_err() { self.fail_dma_out(ch); break; }
            self.periph.gdma.out[ch].buf_pos += take as u32;
            if take < remaining { break; }
            // OUT_AUTO_WRBACK (CONF0 bit 2) hands the descriptor back to the CPU
            if c.conf0 & (1 << 2) != 0 && self.write32_unpriced(c.desc, control & !(1 << 31)).is_err() { self.fail_dma_out(ch); break; }
            let r = &mut self.periph.gdma.out[ch];
            r.int_raw |= 1 << 0;
            if d.eof { r.int_raw |= 1 << 1; r.eof_desc = c.desc; }
            r.buf_pos = 0;
            if d.next == 0 { r.running = false; r.desc = 0; r.int_raw |= 1 << 3; break; }
            r.desc = d.next;
            if d.eof { break; }
        }
        bytes
    }

    /// Whether the descriptor chain of the GDMA out-channel bound to LCD_CAM comes back to a
    /// descriptor it passed (a ring) rather than ending, read without moving the channel.
    fn lcd_chain_loops(&mut self) -> bool {
        let Some(ch) = self.periph.gdma.out_channel_for(5) else { return false };
        let mut desc = self.periph.gdma.out[ch].desc;
        let mut seen = HashSet::new();
        for _ in 0..GDMA_DESCRIPTOR_STEP_BUDGET {
            if desc == 0 { return false; }
            if !seen.insert(desc) { return true; }
            match self.try_dma_desc(desc) { Ok((_, d)) => desc = d.next, Err(_) => return false }
        }
        true
    }

    /// The always-out data phase on a looping chain: the words the pixel clock has sent since the
    /// last call leave the GDMA channel, `LCD_STREAM_BATCH` at a time or more. Each descriptor
    /// emptied completes as in hardware (owner written back with OUT_AUTO_WRBACK, OUT_DONE,
    /// OUT_EOF with OUT_EOF_DES_ADDR for a descriptor marked EOF, OUT_DSCR_ERR for one not owned
    /// under OUT_CHECK_OWNER), at most a batch later than on silicon. The board gets the words
    /// while it samples them (`lcd_stream_wanted`); otherwise only the descriptors are read. A
    /// chain that ends after all ends the phase with LCD_TRANS_DONE; a stopped channel leaves
    /// the LCD's FIFO empty and the clock runs on with nothing (guess: the lines hold).
    fn lcd_stream_step(&mut self) {
        let cam = &self.periph.lcd_cam;
        if self.cycles < cam.stream_start { return; }
        let cycles_per_word = crate::periph::CPU_HZ as f64 / cam.pclk_hz().max(1.0);
        let due = ((self.cycles - cam.stream_start) as f64 / cycles_per_word) as u64;
        let words = due.saturating_sub(cam.stream_words);
        if words < LCD_STREAM_BATCH { return; }
        let user = cam.lcd_user;
        let width = if user & (1 << 23) != 0 { 2 } else { 1 };
        self.periph.lcd_cam.stream_words = due;
        let wanted = self.board.lcd_stream_wanted(self.cycles);
        let mut want = words as usize * width;
        let mut bytes = Vec::with_capacity(if wanted { want.min(LCD_STREAM_MAX_BYTES) } else { 0 });
        let mut idle = 0usize;                                      // descriptors passed without data
        let mut ended = false;
        while want > 0 {
            let Some(ch) = self.periph.gdma.out_channel_for(5) else { break };
            let c = self.periph.gdma.out[ch];
            if c.desc == 0 { break; }
            let Ok((control, d)) = self.try_dma_desc(c.desc) else { self.fail_dma_out(ch); break };
            if c.conf1 & (1 << 12) != 0 && !d.owner_dma { self.fail_dma_out(ch); break; }
            let remaining = d.length.saturating_sub(c.buf_pos) as usize;
            let take = remaining.min(want);
            if take > 0 {
                idle = 0;
                if wanted && bytes.len() < LCD_STREAM_MAX_BYTES && self.append_mapped_bytes(d.buf.wrapping_add(c.buf_pos), take, &mut bytes).is_err() { self.fail_dma_out(ch); break; }
                want -= take;
                self.periph.gdma.out[ch].buf_pos += take as u32;
                if take < remaining { break; }
            } else {
                idle += 1;
                if idle > GDMA_DESCRIPTOR_STEP_BUDGET { break; }    // a ring of empty descriptors
            }
            if c.conf0 & (1 << 2) != 0 && self.write32_unpriced(c.desc, control & !(1 << 31)).is_err() { self.fail_dma_out(ch); break; }
            let r = &mut self.periph.gdma.out[ch];
            r.int_raw |= 1 << 0;
            if d.eof { r.int_raw |= 1 << 1; r.eof_desc = c.desc; }
            r.buf_pos = 0;
            self.irq_dirty = true;
            if d.next == 0 { r.running = false; r.desc = 0; r.int_raw |= 1 << 3; ended = true; break; }
            r.desc = d.next;
        }
        if wanted && !bytes.is_empty() {
            let words = lcd_words(user, bytes);
            let pins = self.periph.lcd_cam.stream_pins;
            self.board.lcd_stream(self.cycles, &pins, &words);
        }
        if ended {
            let cam = &mut self.periph.lcd_cam;
            cam.i80_stream = false;
            cam.i80_until = Some(self.cycles + cycles_per_word.ceil() as u64);   // the back blank cycle
        }
    }

    /// Ends the running i80 transaction once its time is over.
    pub(super) fn lcd_i80_step(&mut self) {
        if self.periph.lcd_cam.i80_start { self.lcd_i80_start(); }
        if self.periph.lcd_cam.i80_stream { self.lcd_stream_step(); }
        if self.periph.lcd_cam.i80_until.is_some_and(|t| self.cycles >= t) {
            self.periph.lcd_cam.i80_done();
            self.irq_dirty = true;
        }
    }

    /// Gather a finite crypto transaction. Descriptor visits bound both runtime and allocation
    /// (4096 * 4095 bytes maximum); a visited set rejects cycles independently of owner checking.
    fn gather_dma_out(&mut self, ch: usize, limit: usize) -> Result<Vec<u8>, DmaDescriptorFault> {
        let mut input = Vec::new();
        let mut desc = self.periph.gdma.out[ch].desc;
        let mut visited = HashSet::new();
        let mut walk = DescriptorWalk::new(GDMA_DESCRIPTOR_STEP_BUDGET);
        while desc != 0 && input.len() < limit {
            if !visited.insert(desc) { return Err(DmaDescriptorFault::Cycle { descriptor: desc }); }
            let (control, d) = walk.read(self, desc)?;
            if self.periph.gdma.out[ch].conf1 & (1 << 12) != 0 && !d.owner_dma { return Err(DmaDescriptorFault::NotOwned { descriptor: desc }); }
            let take = (d.length as usize).min(limit - input.len());
            self.append_mapped_bytes(d.buf, take, &mut input).map_err(|(address, fault)|
                DmaDescriptorFault::BufferRead { descriptor: desc, address, fault })?;
            // OUT_AUTO_WRBACK (CONF0 bit 2) hands the descriptor back to the CPU
            if self.periph.gdma.out[ch].conf0 & (1 << 2) != 0 {
                self.write32_unpriced(desc, control & !(1 << 31)).map_err(|fault|
                    DmaDescriptorFault::Writeback { descriptor: desc, fault })?;
            }
            self.periph.gdma.out[ch].int_raw |= 1 << 0;
            if d.eof {
                self.periph.gdma.out[ch].int_raw |= 1 << 1;
                self.periph.gdma.out[ch].eof_desc = desc;
                break;
            }
            desc = d.next;
        }
        Ok(input)
    }

    /// Shared camera/crypto receive path. A malformed destination never reports successful EOF.
    pub(super) fn scatter_dma_in(&mut self, ch: usize, data: &[u8], eof_bytes: Option<u32>, finish: bool) -> Result<(), ()> {
        let mut r = self.periph.gdma.inp[ch];
        r.remount(&mut SdmmcMemory(self));
        self.periph.gdma.inp[ch] = r;
        let mut pos = 0usize;
        let mut walk = DescriptorWalk::new(GDMA_DESCRIPTOR_STEP_BUDGET);
        while pos < data.len() || (finish && self.periph.gdma.inp[ch].rx_eof_pos != 0) {
            let mut r = self.periph.gdma.inp[ch];
            // IDF v5.5.4 soc/gdma_reg.h: IN_DSCR_EMPTY bit 4 means data remains
            // but there is no more inlink; CHECK_OWNER is bit 12.
            if r.desc == 0 {
                // Belt-and-braces: a live receive with no descriptor must still have data left.
                if pos < data.len() { self.periph.gdma.inp[ch].no_descriptor(); }
                return Err(());
            }
            let (control, d) = walk.read(self, r.desc).map_err(|_| ())?;
            if (r.conf1 & (1 << 12) != 0 && !d.owner_dma) || d.size == 0 || r.buf_pos > d.size { return Err(()); }
            let until_eof = eof_bytes.unwrap_or(u32::MAX).checked_sub(r.rx_eof_pos).filter(|n| *n != 0).ok_or(())?;
            let n = (d.size - r.buf_pos).min(until_eof) as usize;
            let n = n.min(data.len() - pos);
            let dest = d.buf.checked_add(r.buf_pos).ok_or(())?;
            let end = dest.checked_add(n as u32).ok_or(())?;
            // DMA buffers are memory, never MMIO.
            if n != 0 && (Self::is_periph(dest) || Self::is_periph(end - 1)) { return Err(()); }
            let mut i = 0;
            while i < n && (dest + i as u32) & 3 != 0 {
                self.write8_unpriced(dest + i as u32, data[pos + i]).map_err(|_| ())?;
                i += 1;
            }
            while i + 4 <= n {
                let word = u32::from_le_bytes(data[pos + i..pos + i + 4].try_into().unwrap());
                self.write32_unpriced(dest + i as u32, word).map_err(|_| ())?;
                i += 4;
            }
            while i < n {
                self.write8_unpriced(dest + i as u32, data[pos + i]).map_err(|_| ())?;
                i += 1;
            }
            pos += n;
            r.buf_pos += n as u32;
            r.rx_eof_pos += n as u32;
            let eof = eof_bytes == Some(r.rx_eof_pos) || finish;
            // Keep a final full descriptor pending in VS_EOF mode until VSYNC marks it.
            if (eof || (r.buf_pos == d.size && (eof_bytes.is_some() || pos < data.len())))
                && !self.dma_close_in(&mut r, control, d.next, eof) { return Err(()); }
            self.periph.gdma.inp[ch] = r;
        }
        Ok(())
    }

    /// Feed SHA from its GDMA out channel (peripheral 7).
    pub(super) fn sha_dma_step(&mut self) {
        self.periph.sha.dma_pending = false;
        let want = (self.periph.sha.block_num as usize).saturating_mul(self.periph.sha.block_bytes());
        let Some(ch) = self.periph.gdma.out_channel_for(7) else { self.periph.sha.busy = false; return };
        // Direct users can set block_num as well as firmware. Reject oversized work before allocating.
        if want > GDMA_DESCRIPTOR_STEP_BUDGET * 4095 {
            self.fail_dma_out(ch); self.periph.sha.busy = false; return;
        }
        let Ok(input) = self.gather_dma_out(ch, want) else {
            self.fail_dma_out(ch); self.periph.sha.busy = false; return;
        };
        if input.len() != want {
            self.fail_dma_out(ch); self.periph.sha.busy = false; return;
        }
        let bs = self.periph.sha.block_bytes();
        let mut first = self.periph.sha.dma_first;
        for block in input.chunks(bs) {
            self.periph.sha.hash_block(block, first);
            first = false;
        }
        self.periph.sha.busy = false;
        self.irq_dirty = true;
    }

    /// The USB frames that are due: the host's transactions, with the OTG core's buffer DMA
    /// before them (IN data fetched into the TX FIFOs) and after them (received packets stored).
    pub(super) fn usb_frames(&mut self) {
        let before = self.periph.usb_otg.core.irq();
        while self.periph.usb_otg.frames_due > 0 {
            self.periph.usb_otg.frames_due -= 1;
            if self.periph.usb_otg.core.host_mode() { self.usb_host_frame(); continue; }
            self.usb_dma();
            self.periph.usb_otg.frame();
            self.usb_dma();
        }
        self.irq_dirty |= before != self.periph.usb_otg.core.irq();
    }

    /// A frame of the core in host mode: its scatter/gather DMA reaches memory as the CPU's
    /// unpriced accesses do; the device is the one on the pins while the core has the transceiver.
    fn usb_host_frame(&mut self) {
        struct Mem<'a>(&'a mut SocBus);
        impl esp_periph::dwc2::DmaMem for Mem<'_> {
            fn read(&mut self, addr: u32, buf: &mut [u8]) -> bool {
                let mut ok = true;
                for (i, b) in buf.iter_mut().enumerate() { *b = self.0.read8_unpriced(addr.wrapping_add(i as u32)).unwrap_or_else(|_| { ok = false; 0 }); }
                ok
            }
            fn write(&mut self, addr: u32, data: &[u8]) -> bool {
                data.iter().enumerate().all(|(i, &b)| self.0.write8_unpriced(addr.wrapping_add(i as u32), b).is_ok())
            }
        }
        let now_us = self.now_us();
        let wired = self.periph.usb_otg.wired();
        let mut core = std::mem::take(&mut self.periph.usb_otg.core);
        let mut dev = self.periph.usb_otg.device.take();
        let port = if wired { dev.as_deref_mut().map(|d| -> &mut (dyn esp_periph::UsbPort + Send) { d }) } else { None };
        core.host_frame(&mut Mem(self), port, now_us);
        self.periph.usb_otg.core = core;
        self.periph.usb_otg.device = dev;
    }

    fn usb_dma(&mut self) {
        use esp_periph::dwc2::DmaOp;
        while let Some(op) = self.periph.usb_otg.core.dma_next() {
            let ok = match &op {
                DmaOp::Fetch { ep, addr, len } => {
                    let data: Result<Vec<u8>, _> = (0..*len as u32).map(|i| self.read8_unpriced(addr.wrapping_add(i))).collect();
                    match data { Ok(d) => { self.periph.usb_otg.core.dma_fetched(*ep, &d); true } Err(_) => false }
                }
                DmaOp::Store { addr, data, .. } => data.iter().enumerate().all(|(i, &b)| self.write8_unpriced(addr.wrapping_add(i as u32), b).is_ok()),
            };
            if !ok { self.periph.usb_otg.core.dma_failed(&op); }
        }
    }

    pub(super) fn aes_dma_step(&mut self) {
        self.periph.aes.dma_pending = false;
        let (Some(out_ch), Some(in_ch)) = (self.periph.gdma.out_channel_for(6), self.periph.gdma.in_channel_for(6)) else {
            self.periph.aes.state = 2; self.periph.aes.int_raw |= 1; self.irq_dirty = true; return;
        };
        let Ok(input) = self.gather_dma_out(out_ch, usize::MAX) else {
            self.fail_dma_out(out_ch); self.periph.aes.state = 0; return;
        };
        if self.debug.has("aes") {
            eprintln!("[aes] dma block_mode={} num_blocks={} mode={} bytes={}", self.periph.aes.block_mode, self.periph.aes.num_blocks, self.periph.aes.mode, input.len());
        }
        let output = self.periph.aes.transform_blocks(&input);
        if self.scatter_dma_in(in_ch, &output, Some(output.len() as u32), false).is_err() {
            self.fail_dma_in(in_ch); self.periph.aes.state = 0; return;
        }
        self.periph.aes.state = 2;                                              // DONE
        self.periph.aes.int_raw |= 1;
        self.irq_dirty = true;
    }

}

/// An out-channel read byte by byte, for a stream whose parts the peripheral interprets (SCT):
/// a descriptor read only in part keeps its rest, as in a data phase.
#[derive(emu_snap::Snap)]
struct OutStream { ch: esp_periph::gdma::GdmaOutCh, fault: bool }
impl OutStream {
    fn bytes(&mut self, bus: &mut SocBus, mut n: usize, out: &mut Vec<u8>) -> bool {
        let mut steps = 0;
        while n > 0 {
            if !self.ch.running || self.ch.desc == 0 { return false; }
            steps += 1;
            if steps > 4096 { self.fault = true; return false; }
            let Ok((_, d)) = bus.try_dma_desc(self.ch.desc) else { self.fault = true; return false };
            if !d.owner_dma { self.fault = true; return false; }
            let left = d.length.saturating_sub(self.ch.buf_pos) as usize;
            let take = left.min(n);
            if take > 0 {
                if bus.append_mapped_bytes(d.buf.wrapping_add(self.ch.buf_pos), take, out).is_err() { self.fault = true; return false; }
                self.ch.buf_pos += take as u32;
                n -= take;
            }
            if self.ch.buf_pos >= d.length {
                self.ch.int_raw |= 1 << 0;                               // OUT_DONE
                if d.eof { self.ch.int_raw |= 1 << 1; self.ch.eof_desc = self.ch.desc; }
                if d.next == 0 { self.ch.running = false; self.ch.desc = 0; self.ch.int_raw |= 1 << 3; } else { self.ch.desc = d.next; }
                self.ch.buf_pos = 0;
            }
        }
        true
    }
    fn word(&mut self, bus: &mut SocBus) -> Option<u32> {
        let mut b = Vec::with_capacity(4);
        self.bytes(bus, 4, &mut b).then(|| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
}

/// What LCD_CAM's camera side sees of a sensor on `dvp` through the GPIO matrix: its frame sync,
/// its pixel clock and line valid, and which of its data lines each CAM_DATA_IN bit reads.
#[derive(Debug, PartialEq)]
pub(super) enum DvpSeen {
    /// CAM_V_SYNC does not come from the sensor's VSYNC: no frame starts
    NoVsync,
    /// CAM_PCLK or CAM_H_ENABLE does not come from the sensor: frames start, no byte is taken
    NoData,
    /// the bytes as captured: `None` as the sensor sends them, else through the table
    Data(Option<Box<[u8; 256]>>),
}

/// CAM_DATA_IN0_IDX 133 .. CAM_DATA_IN7_IDX 140, CAM_PCLK_IDX 149, CAM_H_ENABLE_IDX 150,
/// CAM_V_SYNC_IDX 152 (ESP-IDF components/soc/esp32s3/include/soc/gpio_sig_map.h L235-L273);
/// GPIO_FUNCn_IN_SEL_CFG: the pin in bits 0..5 (0x38 a constant high, 0x3C low), the inversion in
/// bit 6, routed through the matrix while bit 7 is set (the S3 TRM, GPIO chapter). The camera
/// signals have no IO MUX path: a signal the matrix does not route reads its constant. In VH/DE
/// mode, as esp32-camera and esp_cam_ctlr_dvp set it up, CAM_H_SYNC is tied high and not used.
/// Not modelled: the inversion bits of the sync and clock inputs (the sensors' polarities are not
/// modelled either); a data bit read from a pin the sensor does not drive keeps the level that pin
/// had at VSYNC.
pub(super) fn dvp_seen(gpio: &esp_periph::Gpio, dvp: &esp_soc::board::DvpPins) -> DvpSeen {
    let route = |sig: usize| -> (Option<u8>, bool) {
        let sel = gpio.func_in_sel[sig];
        let inv = sel & 0x40 != 0;
        if sel & 0x80 == 0 { return (None, inv); }
        let pin = (sel & 0x3f) as u8;
        ((pin < 49).then_some(pin), inv)
    };
    if route(152).0 != Some(dvp.vsync) { return DvpSeen::NoVsync; }
    if route(149).0 != Some(dvp.pclk) || route(150).0 != Some(dvp.href) { return DvpSeen::NoData; }
    // each captured bit: the sensor's bit on the pin it reads, else that pin's level or the constant
    let bits: Vec<(Result<usize, bool>, bool)> = (0..8).map(|i| {
        let sel = gpio.func_in_sel[133 + i];
        let (pin, inv) = route(133 + i);
        let src = match pin {
            Some(p) => dvp.data.iter().position(|&d| d == p).ok_or_else(|| gpio.level(p)),
            None => Err(sel & 0x80 != 0 && sel & 0x3f == 0x38),
        };
        (src, inv)
    }).collect();
    if bits.iter().enumerate().all(|(i, (s, inv))| *s == Ok(i) && !inv) { return DvpSeen::Data(None); }
    let mut lut = Box::new([0u8; 256]);
    for (v, out) in lut.iter_mut().enumerate() {
        *out = bits.iter().enumerate().fold(0u8, |acc, (i, (s, inv))| {
            let bit = match s { Ok(j) => v >> j & 1 != 0, Err(level) => *level };
            acc | (((bit ^ inv) as u8) << i)
        });
    }
    DvpSeen::Data(Some(lut))
}
