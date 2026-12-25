//! The receive list of Espressif's WiFi MACs: what the MAC stores of a frame, and how it lays that
//! over the descriptors (size and length, `has_data` in bit 30, owner in bit 31; the buffer; the
//! next descriptor). The receive header in front of the frame is the chip's (`rx_ctrl`).
//!
//! - The FCS is not stored, nor the MIC of a frame the MAC decrypted; the header's `sig_len` counts
//!   both. esp-wifi-hal found this on the ESP32 and S2, together with the padding to a word
//!   (`BorrowedBuffer::padded_buffer`, `trailer_length`:
//!   <https://github.com/esp32-open-mac/esp-wifi-hal/blob/70549c35d939b8cfa9be8a833848a52bf97bd05e/esp-wifi-hal/src/borrowed_buffer.rs#L24-L66>),
//!   and `wDev_IndicateAmpdu` in the ESP32's libpp (ESP-IDF v5.5) steps from subframe to subframe by
//!   that length: 4 bytes and `sig_len` - 4, less 8 when the frame is protected and an address
//!   filter matched, rounded up to 4.
//! - A frame longer than its buffer goes on in the next descriptor; only the last one gets
//!   `has_data`. libpp counts descriptors up to that bit and joins them, all but the last full
//!   (`wdevProcessRxSucDataAll`, `wDev_IndicateFrame`; ESP32, S3, C3, C5, C6 and S31).
//!
//! Known discrepancies:
//! - The S3 and C3 copy of `wDev_IndicateAmpdu` steps the same way, but nothing calls it; that these
//!   chips store no FCS and MIC is taken from the S2, whose receive header is theirs. For the C5, C6
//!   and S31 it is a guess: ESP-IDF only names a `dump_len`, "the MPDU excluding the FCS".
//! - What the MAC does with a frame the list has no room for is not known: here it stores nothing.
//! - Each subframe of an A-MPDU gets a header and descriptors of its own; the ESP32 stores the
//!   subframes of one A-MPDU behind each other.

const OWNER: u32 = 1 << 31;
const HAS_DATA: u32 = 1 << 30;
/// CCMP-128's, the only cipher of the world's access point.
const MIC: usize = 8;

/// The guest's memory as the MAC's DMA reaches it.
pub trait RxMemory {
    /// 0 where nothing is mapped.
    fn rx_word(&mut self, addr: u32) -> u32;
    fn rx_store(&mut self, addr: u32, data: &[u8]) -> bool;
}

/// How a chip's MAC keeps its list.
#[derive(Clone, Copy)]
pub struct RxList {
    /// the high bits of every descriptor's address; the registers hold the low 20
    pub base: u32,
    /// the width of a descriptor's size and length fields
    pub length_bits: u32,
}

/// Where a stored frame ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Filled {
    /// the descriptor with `has_data`
    pub last: u32,
    /// the next one, as `last` names it
    pub next: u32,
}

/// The part of an MPDU (without its FCS) that reaches memory; `matched`: an address filter took it.
pub fn stored_mpdu(mpdu: &[u8], matched: bool) -> &[u8] {
    let decrypted = matched && mpdu.get(1).is_some_and(|flags| flags & 0x40 != 0);
    &mpdu[..mpdu.len().saturating_sub(if decrypted { MIC } else { 0 })]
}

impl RxList {
    /// A receive header and the MPDU behind it, into the list from descriptor `first` on. None, and
    /// nothing changed, when the descriptors the MAC owns cannot hold them.
    pub fn store(self, mem: &mut impl RxMemory, first: u32, header: &[u8], mpdu: &[u8]) -> Option<Filled> {
        let mut data = [header, mpdu].concat();
        data.resize(data.len().next_multiple_of(4), 0);
        let mask = (1 << self.length_bits) - 1;
        let (mut parts, mut next, mut at) = (Vec::<(u32, u32, u32, usize, usize)>::new(), first, 0);
        while at < data.len() {
            if next & 0xf_ffff == 0 { return None; }
            let desc = self.base | (next & 0xf_ffff);
            let (dw0, buf) = (mem.rx_word(desc), mem.rx_word(desc.wrapping_add(4)));
            let len = ((dw0 & mask) as usize).min(data.len() - at);
            if dw0 & (OWNER | HAS_DATA) != OWNER || buf == 0 || len == 0 { return None; }
            // a list that runs in a circle comes back to a descriptor this frame has already
            if parts.iter().any(|&(d, ..)| d == desc) { return None; }
            parts.push((desc, dw0, buf, at, len));
            at += len;
            next = mem.rx_word(desc.wrapping_add(8));
        }
        let last = parts.last()?.0;
        for (desc, dw0, buf, at, len) in parts {
            if !mem.rx_store(buf, &data[at..at + len]) { return None; }
            let dw0 = dw0 & !(mask << self.length_bits) | (len as u32) << self.length_bits;
            let dw0 = if desc == last { dw0 | HAS_DATA } else { dw0 };
            mem.rx_store(desc, &dw0.to_le_bytes());
        }
        Some(Filled { last, next })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: RxList = RxList { base: 0x3fc0_0000, length_bits: 12 };
    struct Ram(Vec<u8>);
    impl RxMemory for Ram {
        fn rx_word(&mut self, addr: u32) -> u32 {
            let o = (addr - LIST.base) as usize;
            u32::from_le_bytes(self.0[o..o + 4].try_into().unwrap())
        }
        fn rx_store(&mut self, addr: u32, data: &[u8]) -> bool {
            let o = (addr - LIST.base) as usize;
            self.0[o..o + data.len()].copy_from_slice(data);
            true
        }
    }
    /// `n` descriptors of `size` bytes from 0x100 on, as the library arms them; the buffers from 0x1000.
    fn ring(n: u32, size: u32) -> Ram {
        let mut m = Ram(vec![0xaa; 0x8000]);
        for i in 0..n {
            let (d, next) = (LIST.base + 0x100 + 12 * i, if i + 1 < n { LIST.base + 0x100 + 12 * (i + 1) } else { 0 });
            for (k, w) in [OWNER | size << 12 | size, LIST.base + 0x1000 + 0x800 * i, next].into_iter().enumerate() {
                m.rx_store(d + 4 * k as u32, &w.to_le_bytes());
            }
        }
        m
    }
    /// A protected data frame around an IP packet of `ip` bytes, with its MIC.
    fn data_frame(ip: usize) -> Vec<u8> {
        let mut f = vec![0x88, 0x42];
        f.extend((2..26 + 8 + 8 + ip + 8).map(|i| i as u8));
        f
    }

    #[test]
    fn a_full_size_frame_fits_the_librarys_buffer() {
        let mut m = ring(2, 1600);
        let f = data_frame(1500);
        let filled = LIST.store(&mut m, 0x100, &[0; 48], stored_mpdu(&f, true));
        assert_eq!(filled, Some(Filled { last: LIST.base + 0x100, next: LIST.base + 0x10c }));
        // 48 + 26 + 8 + 8 + 1500, padded to a word; neither MIC nor FCS
        assert_eq!(m.rx_word(LIST.base + 0x100), OWNER | HAS_DATA | 1592 << 12 | 1600);
        assert_eq!(m.0[0x1030..0x1030 + 1542], f[..1542]);
        assert_eq!(m.0[0x1000 + 1590..0x1000 + 1593], [0, 0, 0xaa]);
    }

    #[test]
    fn only_a_decrypted_frame_loses_its_mic() {
        let f = data_frame(100);
        assert_eq!(stored_mpdu(&f, true).len(), f.len() - 8);
        assert_eq!(stored_mpdu(&f, false).len(), f.len());
        assert_eq!(stored_mpdu(&[0x80; 60], true).len(), 60);
    }

    #[test]
    fn a_frame_longer_than_its_buffer_goes_on_in_the_next() {
        let mut m = ring(4, 512);
        let f = data_frame(1000);
        let filled = LIST.store(&mut m, 0x100, &[7; 48], &f).unwrap();
        assert_eq!(filled, Filled { last: LIST.base + 0x118, next: LIST.base + 0x124 });
        let words: Vec<u32> = (0..4).map(|i| m.rx_word(LIST.base + 0x100 + 12 * i)).collect();
        let total = (48 + f.len() as u32).next_multiple_of(4);
        assert_eq!(words, [OWNER | 512 << 12 | 512, OWNER | 512 << 12 | 512, OWNER | HAS_DATA | (total - 1024) << 12 | 512, OWNER | 512 << 12 | 512]);
        let stored = [&m.0[0x1000..0x1200], &m.0[0x1800..0x1a00], &m.0[0x2000..0x2200]].concat();
        assert_eq!(stored[48..48 + f.len()], f);
    }

    #[test]
    fn a_frame_the_list_has_no_room_for_changes_nothing() {
        let mut m = ring(2, 512);
        let before = m.0.clone();
        assert_eq!(LIST.store(&mut m, 0x100, &[0; 48], &data_frame(1000)), None);
        // a descriptor software has not recycled ends the room, as the end of the list does
        let full = OWNER | HAS_DATA | 512 << 12 | 512;
        m.rx_store(LIST.base + 0x10c, &full.to_le_bytes());
        assert_eq!(LIST.store(&mut m, 0x100, &[0; 48], &data_frame(600)), None);
        m.rx_store(LIST.base + 0x10c, &(OWNER | 512 << 12 | 512).to_le_bytes());
        assert!(m.0 == before);
    }
}
