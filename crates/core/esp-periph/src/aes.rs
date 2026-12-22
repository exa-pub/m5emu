use crate::device::{Device, WriteEffect};
use crate::regram::RegRam;

// ------------------------------------------------------------------ AES accelerator (0x6003A000)
/// The block-mode AES accelerator. Firmware writes the key, the mode and one 16-byte block, pulses
/// TRIGGER and polls STATE until it reads idle again. Used by mbedTLS and — the reason it is here —
/// by the WPA supplicant to unwrap the group key during the four-way handshake.
#[derive(emu_snap::Snap)]
pub struct Aes { pub key: [u32; 8], pub text_in: [u32; 4], pub text_out: [u32; 4], pub mode: u32, pub blocks: u64,
                 pub dma: bool, pub block_mode: u32, pub num_blocks: u32, pub iv: [u32; 4], pub state: u32,
                 pub dma_pending: bool, pub int_raw: u32, pub int_ena: u32,
                 /// GCM (the P4 and S31): the hash subkey, the counter block J0, the tag, the blocks of
                 /// additional data and the valid bits of the last block of text (0: all)
                 h: [u32; 4], j0: [u32; 4], tag: [u32; 4], aad_blocks: u32, last_bits: u32, ram: RegRam }
/// BLOCK_MODE of GCM (`esp_aes_mode_t`)
const GCM: u32 = 6;
fn bytes(words: &[u32; 4]) -> [u8; 16] { std::array::from_fn(|i| words[i / 4].to_le_bytes()[i % 4]) }
fn words(bytes: [u8; 16]) -> [u32; 4] { std::array::from_fn(|i| u32::from_le_bytes(std::array::from_fn(|k| bytes[4 * i + k]))) }
impl Aes {
    pub fn new() -> Self { Aes { key: [0; 8], text_in: [0; 4], text_out: [0; 4], mode: 0, blocks: 0, dma: false, block_mode: 0,
                                num_blocks: 0, iv: [0; 4], state: 0, dma_pending: false, int_raw: 0, int_ena: 0,
                                h: [0; 4], j0: [0; 4], tag: [0; 4], aad_blocks: 0, last_bits: 0, ram: RegRam::new() } }
    pub fn irq(&self) -> bool { self.int_raw & self.int_ena != 0 }
    /// key bytes selected by the mode register (0/1/2 = 128/192/256, +4 = decrypt)
    pub fn key_bytes(&self) -> Vec<u8> {
        let words = ((self.mode & 3) + 2) as usize * 2;
        let mut k = Vec::with_capacity(words * 4);
        for w in &self.key[..words.min(8)] { k.extend_from_slice(&w.to_le_bytes()); }
        k
    }
    pub fn decrypting(&self) -> bool { self.mode & 4 != 0 }
    /// Transform DMA input with the selected chaining mode, updating the IV and block counter.
    /// A short final block is zero-padded, matching the register-mode block input.
    pub fn transform_blocks(&mut self, input: &[u8]) -> Vec<u8> {
        if self.block_mode == GCM { return self.transform_gcm(input); }
        let key = self.key_bytes();
        let decrypt = self.decrypting();
        let mut iv = [0u8; 16];
        for (i, word) in self.iv.iter().enumerate() { iv[4 * i..4 * i + 4].copy_from_slice(&word.to_le_bytes()); }
        let mut output = Vec::with_capacity(input.len());
        for chunk in input.chunks(16) {
            let mut block = [0u8; 16];
            block[..chunk.len()].copy_from_slice(chunk);
            let out = match self.block_mode {
                1 => { // CBC
                    let ciphertext = block;
                    if !decrypt { for i in 0..16 { block[i] ^= iv[i]; } }
                    let mut out = crate::crypto::aes_block(&key, &block, decrypt);
                    if decrypt { for i in 0..16 { out[i] ^= iv[i]; } iv = ciphertext; } else { iv = out; }
                    out
                }
                2 | 3 => { // OFB and CTR both encrypt the IV to generate a keystream.
                    let stream = crate::crypto::aes_block(&key, &iv, false);
                    for i in 0..16 { block[i] ^= stream[i]; }
                    if self.block_mode == 2 { iv = stream; }
                    else { for byte in iv.iter_mut().rev() { *byte = byte.wrapping_add(1); if *byte != 0 { break; } } }
                    block
                }
                4 => { // CFB-8: a byte of keystream for each byte, which then shifts into the IV
                    for byte in &mut block {
                        let out = *byte ^ crate::crypto::aes_block(&key, &iv, false)[0];
                        iv.copy_within(1.., 0);
                        iv[15] = if decrypt { *byte } else { out };
                        *byte = out;
                    }
                    block
                }
                5 => { // CFB-128
                    let stream = crate::crypto::aes_block(&key, &iv, false);
                    let input = block;
                    for i in 0..16 { block[i] ^= stream[i]; }
                    iv = if decrypt { input } else { block };
                    block
                }
                _ => crate::crypto::aes_block(&key, &block, decrypt), // ECB
            };
            output.extend_from_slice(&out);
            self.blocks += 1;
        }
        for (word, bytes) in self.iv.iter_mut().zip(iv.as_chunks::<4>().0) {
            *word = u32::from_le_bytes(*bytes);
        }
        output
    }
    /// GCM over one DMA list, as `esp_aes_process_dma_gcm` of ESP-IDF v5.5 lays it out: AAD_BLOCK_NUM
    /// blocks of additional data, BLOCK_NUM of text, the block of lengths. The text comes out, the
    /// tag stays in T0 (NIST SP 800-38D, algorithms 4 and 5).
    fn transform_gcm(&mut self, input: &[u8]) -> Vec<u8> {
        let (key, decrypt) = (self.key_bytes(), self.decrypting());
        let (h, j0) = (u128::from_be_bytes(bytes(&self.h)), bytes(&self.j0));
        let blocks: Vec<[u8; 16]> = input.chunks(16).map(|c| std::array::from_fn(|i| c.get(i).copied().unwrap_or(0))).collect();
        let text = (self.aad_blocks as usize).min(blocks.len());
        let lengths = (text + self.num_blocks as usize).min(blocks.len());
        let mut hash = 0;
        let mut absorb = |block: &[u8; 16]| hash = crate::crypto::ghash_mul(hash ^ u128::from_be_bytes(*block), h);
        blocks[..text].iter().for_each(&mut absorb);
        let mut counter = j0;
        let mut output = Vec::with_capacity(16 * (lengths - text));
        for (n, block) in blocks[text..lengths].iter().enumerate() {
            let count = u32::from_be_bytes([counter[12], counter[13], counter[14], counter[15]]).wrapping_add(1);
            counter[12..].copy_from_slice(&count.to_be_bytes());
            let stream = crate::crypto::aes_block(&key, &counter, false);
            let out: [u8; 16] = std::array::from_fn(|i| block[i] ^ stream[i]);
            let mut cipher = if decrypt { *block } else { out };
            let bits = self.last_bits & 0x7f;
            if n + 1 == lengths - text && bits != 0 { cipher = (u128::from_be_bytes(cipher) & !(u128::MAX >> bits)).to_be_bytes(); }
            absorb(&cipher);
            output.extend_from_slice(&out);
            self.blocks += 1;
        }
        blocks[lengths..].iter().take(1).for_each(&mut absorb);
        self.tag = words((hash ^ u128::from_be_bytes(crate::crypto::aes_block(&key, &j0, false))).to_be_bytes());
        output
    }
    pub fn read(&mut self, off: u32) -> u32 {
        match off {
            0x00..=0x1c => self.key[(off / 4) as usize],
            0x20..=0x2c => self.text_in[((off - 0x20) / 4) as usize],
            0x30..=0x3c => self.text_out[((off - 0x30) / 4) as usize],
            0x40 => self.mode,
            0x4c => self.state,                          // 0 idle, 2 done (DMA mode waits for done)
            0x50..=0x5c => self.iv[((off - 0x50) / 4) as usize],
            0x60..=0x6c => self.h[((off - 0x60) / 4) as usize], 0x70..=0x7c => self.j0[((off - 0x70) / 4) as usize],
            0x80..=0x8c => self.tag[((off - 0x80) / 4) as usize],
            0xa0 => self.aad_blocks, 0xa4 => self.last_bits,
            0x90 => self.dma as u32, 0x94 => self.block_mode, 0x98 => self.num_blocks,
            0xb0 => self.int_ena,
            _ => self.ram.fallback_read(off),
        }
    }
    pub fn write(&mut self, off: u32, v: u32) {
        match off {
            0x00..=0x1c => self.key[(off / 4) as usize] = v,
            0x20..=0x2c => self.text_in[((off - 0x20) / 4) as usize] = v,
            0x40 => self.mode = v,
            0x50..=0x5c => self.iv[((off - 0x50) / 4) as usize] = v,
            0x60..=0x6c => self.h[((off - 0x60) / 4) as usize] = v,
            0x70..=0x7c => self.j0[((off - 0x70) / 4) as usize] = v,
            0x80..=0x8c => self.tag[((off - 0x80) / 4) as usize] = v,
            0xa0 => self.aad_blocks = v, 0xa4 => self.last_bits = v & 0x7f,
            // in GCM the trigger only makes the hash subkey, and CONTINUE starts the DMA (`aes_hal.c`)
            0x48 if v & 1 != 0 && self.block_mode == GCM => { self.h = words(crate::crypto::aes_block(&self.key_bytes(), &[0; 16], false)); self.state = 0; }
            0xa8 => if v & 1 != 0 && self.block_mode == GCM { self.state = 1; self.dma_pending = true; },
            0x90 => self.dma = v & 1 != 0,
            0x94 => self.block_mode = v,
            0x98 => self.num_blocks = v,
            0xac => { if v & 1 != 0 { self.int_raw = 0; } }
            0xb0 => self.int_ena = v,
            0xb8 => { self.state = 0; self.dma_pending = false; }              // DMA_EXIT
            0x48 => if v & 1 != 0 {
                if self.dma { self.state = 1; self.dma_pending = true; }        // the bus walks the descriptors
                else { self.transform(); self.state = 0; }
            },
            _ => self.ram.fallback_write(off, v),
        }
    }
    fn transform(&mut self) {
        let key = self.key_bytes();
        let mut block = [0u8; 16];
        for (i, w) in self.text_in.iter().enumerate() { block[4 * i..4 * i + 4].copy_from_slice(&w.to_le_bytes()); }
        let out = crate::crypto::aes_block(&key, &block, self.decrypting());
        for i in 0..4 { self.text_out[i] = u32::from_le_bytes([out[4 * i], out[4 * i + 1], out[4 * i + 2], out[4 * i + 3]]); }
        self.blocks += 1;
    }
}

impl Default for Aes { fn default() -> Self { Self::new() } }

impl Device for Aes {
    fn read(&mut self, off: u32) -> u32 { Aes::read(self, off) }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { Aes::write(self, off, v); WriteEffect::NONE }
    fn irq_sources(&self) -> u64 { self.irq() as u64 }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// NIST SP 800-38A F.3.7, F.3.8 (CFB8-AES128) and F.3.13, F.3.14 (CFB128-AES128).
    #[test]
    fn cfb_modes_match_nist() {
        let plain = hex("6bc1bee22e409f96e93d7e117393172a");
        for (mode, cipher) in [(4, "3b79424c9c0dd436bace9e0ed4586a4f"), (5, "3b3fd92eb72dad20333449f8e83cfb4a")] {
            for (decrypt, input, want) in [(0, plain.clone(), hex(cipher)), (4, hex(cipher), plain.clone())] {
                let mut a = Aes::new();
                for (i, w) in hex("2b7e151628aed2a6abf7158809cf4f3c").chunks(4).enumerate() { a.key[i] = u32::from_le_bytes(w.try_into().unwrap()); }
                for i in 0..4u32 { a.iv[i as usize] = u32::from_le_bytes(std::array::from_fn(|k| 4 * i as u8 + k as u8)); }
                (a.mode, a.block_mode) = (decrypt, mode);
                assert_eq!(a.transform_blocks(&input), want, "mode {mode} decrypt {decrypt}");
            }
        }
    }

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    }

    fn accelerator(block_mode: u32, decrypt: bool, iv: &str) -> Aes {
        let mut aes = Aes::new();
        let key = hex("2b7e151628aed2a6abf7158809cf4f3c");
        for (i, word) in key.as_chunks::<4>().0.iter().enumerate() {
            aes.write(i as u32 * 4, u32::from_le_bytes(*word));
        }
        for (i, word) in hex(iv).as_chunks::<4>().0.iter().enumerate() {
            aes.write(0x50 + i as u32 * 4, u32::from_le_bytes(*word));
        }
        aes.write(0x40, if decrypt { 4 } else { 0 });
        aes.write(0x94, block_mode);
        aes
    }

    #[test]
    fn chaining_matches_nist_vectors_across_dma_requests() {
        // NIST SP 800-38A appendix F: first two AES-128 blocks for ECB, CBC, OFB and CTR.
        // https://nvlpubs.nist.gov/nistpubs/Legacy/SP/nistspecialpublication800-38a.pdf
        let plain = hex("6bc1bee22e409f96e93d7e117393172aae2d8a571e03ac9c9eb76fac45af8e51");
        for (mode, initial_iv, cipher, final_iv) in [
            (0, "000102030405060708090a0b0c0d0e0f",
                "3ad77bb40d7a3660a89ecaf32466ef97f5d3d58503b9699de785895a96fdbaaf", "000102030405060708090a0b0c0d0e0f"),
            (1, "000102030405060708090a0b0c0d0e0f",
                "7649abac8119b246cee98e9b12e9197d5086cb9b507219ee95db113a917678b2", "5086cb9b507219ee95db113a917678b2"),
            (2, "000102030405060708090a0b0c0d0e0f",
                "3b3fd92eb72dad20333449f8e83cfb4a7789508d16918f03f53c52dac54ed825", "d9a4dada0892239f6b8b3d7680e15674"),
            (3, "f0f1f2f3f4f5f6f7f8f9fafbfcfdfeff",
                "874d6191b620e3261bef6864990db6ce9806f66b7970fdff8617187bb9fffdff", "f0f1f2f3f4f5f6f7f8f9fafbfcfdff01"),
        ] {
            let cipher = hex(cipher);
            for decrypt in [false, true] {
                let (input, expected) = if decrypt { (&cipher, &plain) } else { (&plain, &cipher) };
                let mut aes = accelerator(mode, decrypt, initial_iv);
                let mut output = aes.transform_blocks(&input[..16]);
                output.extend(aes.transform_blocks(&input[16..]));
                assert_eq!(&output, expected, "mode {mode}, decrypt {decrypt}");
                assert_eq!(aes.blocks, 2);
                let iv: Vec<u8> = aes.iv.iter().flat_map(|word| word.to_le_bytes()).collect();
                assert_eq!(iv, hex(final_iv), "mode {mode}, decrypt {decrypt}");
            }
        }
    }

    /// ESP-IDF v5.5's `gcm_aes_dma_test` (key 27.., IV B1.. of 16 bytes, 30 bytes of 90.., text 36..),
    /// and the same with a last block of 4 bytes, whose tag is OpenSSL's.
    #[test]
    fn gcm_matches_esp_idfs_vector() {
        let start = |decrypt| {
            let mut a = Aes::new();
            for i in 0..4 { a.write(4 * i, 0x2727_2727); }
            a.write(0x40, if decrypt { 4 } else { 0 });
            a.write(0x94, GCM);
            a.write(0xa0, 2);
            a.write(0x90, 1);
            a.write(0x48, 1);
            assert_eq!(a.read(0x4c), 0, "the subkey needs no DMA");
            // J0 of an IV that is not 12 bytes: GHASH of the IV and its length
            let h = u128::from_be_bytes(bytes(&a.h));
            let j0 = crate::crypto::ghash_mul(crate::crypto::ghash_mul(u128::from_be_bytes([0xb1; 16]), h) ^ 128, h);
            for (i, w) in words(j0.to_be_bytes()).into_iter().enumerate() { a.write(0x70 + 4 * i as u32, w); }
            a
        };
        let list = |text: &[u8]| {
            let mut l = vec![0x90; 30];
            l.extend([0; 2]);
            l.extend(text);
            l.resize(l.len().next_multiple_of(16), 0);
            l.extend((240u64).to_be_bytes());
            l.extend((text.len() as u64 * 8).to_be_bytes());
            l
        };
        let cipher = hex("37994b165f8d27b160729a818d3c6966");
        for (decrypt, text, want) in [(false, vec![0x36; 16], cipher.clone()), (true, cipher, vec![0x36; 16])] {
            let mut a = start(decrypt);
            a.write(0x98, 1);
            a.write(0xa8, 1);
            assert!(a.dma_pending);
            assert_eq!(a.transform_blocks(&list(&text)), want);
            assert_eq!(bytes(&a.tag).to_vec(), hex("45c2a8feff491f458e297441ed9b5428"));
        }
        let mut a = start(false);
        a.write(0x98, 2);
        a.write(0xa4, 32);
        assert_eq!(a.transform_blocks(&list(&[0x36; 20]))[16..20], hex("a62a9148"));
        assert_eq!(bytes(&a.tag).to_vec(), hex("c4af6ba25adf248f9f6a111d2076053b"));
    }
}
