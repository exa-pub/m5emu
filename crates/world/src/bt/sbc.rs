//! SBC (low-complexity subband coding) encoder, the codec every A2DP device must support.
//!
//! The simulated phone uses it to turn PCM into the frames that firmware under emulation
//! receives over an A2DP stream. It is a straightforward floating-point rendering of the
//! encoder that the A2DP specification describes; it makes no attempt to be bit-exact with
//! any fixed-point encoder (none is required to be: only the bitstream is normative).
//!
//! Sources. Every rule below cites its section of
//! [A2DP] Bluetooth SIG, *Advanced Audio Distribution Profile* v1.4, Appendix B "Technical
//! Specification of SBC":
//! <https://www.bluetooth.com/wp-content/uploads/Files/Specification/HTML/A2DP_v1.4/out/en/index-en.html>
//! (figures B.6.6 / B.7.1 flow diagrams: `.../A2DP_v1.4/out/en/image/167d1edbb997c0.png`
//! and `.../image/167d1edbba34fb.png`).
//! Tables were cross-checked against two public implementations:
//! [IDF] ESP-IDF v5.5 (commit 8c750b088c7cd857d079c0eeb495da199b359461) Bluedroid SBC,
//! <https://github.com/espressif/esp-idf/tree/8c750b088c7cd857d079c0eeb495da199b359461/components/bt/host/bluedroid/external/sbc>,
//! and [BlueZ] libsbc at commit b3deb8a5dcfb42d8c10ba1f2f1ac9bd7bf7271cc,
//! <https://git.kernel.org/pub/scm/bluetooth/sbc.git/tree/sbc?id=b3deb8a5dcfb42d8c10ba1f2f1ac9bd7bf7271cc>.

use std::f64::consts::PI;
use std::sync::OnceLock;

/// Channel mode, with the values of the `channel_mode` header field ([A2DP] B.5.1,
/// Table 8.18).
#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub enum ChannelMode {
    Mono = 0,
    DualChannel = 1,
    Stereo = 2,
    JointStereo = 3,
}

/// Bit allocation method, with the values of the `allocation_method` header field
/// ([A2DP] B.5.1, Table 8.19).
#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub enum Allocation {
    Loudness = 0,
    Snr = 1,
}

/// Stream parameters, as negotiated in the A2DP SBC codec capabilities.
#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub struct SbcConfig {
    /// 16000, 32000, 44100 or 48000 Hz.
    pub sample_rate: u32,
    pub channel_mode: ChannelMode,
    /// 4, 8, 12 or 16 blocks per frame.
    pub blocks: u8,
    /// 4 or 8 subbands.
    pub subbands: u8,
    pub allocation: Allocation,
    /// At most 16 × subbands for mono and dual channel, 32 × subbands (and 255) for stereo
    /// and joint stereo ([A2DP] B.5.1, `bitpool`).
    pub bitpool: u8,
}

impl SbcConfig {
    /// `nrof_channels` ([A2DP] Table 8.18).
    pub fn channels(&self) -> usize {
        if self.channel_mode == ChannelMode::Mono {
            1
        } else {
            2
        }
    }

    /// The largest bitpool the header allows for this channel mode ([A2DP] B.5.1).
    pub fn max_bitpool(&self) -> u8 {
        let per_channel = 16 * u32::from(self.subbands);
        match self.channel_mode {
            ChannelMode::Mono | ChannelMode::DualChannel => per_channel as u8,
            ChannelMode::Stereo | ChannelMode::JointStereo => (2 * per_channel).min(255) as u8,
        }
    }

    /// The `sampling_frequency` field ([A2DP] Table 8.16), also the row of the offset tables.
    fn freq_index(&self) -> usize {
        match self.sample_rate {
            16000 => 0,
            32000 => 1,
            44100 => 2,
            48000 => 3,
            r => panic!("SBC: unsupported sample rate {r}"),
        }
    }
}

/// Syncword of every SBC frame, %10011100 ([A2DP] B.5.1).
const SYNCWORD: u8 = 0x9C;

/// Loudness offsets for four subbands, indexed `[sampling_frequency][sb]` ([A2DP] B.8,
/// Table 8.21). Identical to `sbc_enc_as16Offset4` in [IDF]
/// <https://github.com/espressif/esp-idf/blob/8c750b088c7cd857d079c0eeb495da199b359461/components/bt/host/bluedroid/external/sbc/encoder/srce/sbc_enc_bit_alloc_mono.c#L34>
/// and `sbc_offset4` in [BlueZ]
/// <https://git.kernel.org/pub/scm/bluetooth/sbc.git/tree/sbc/sbc_tables.h?id=b3deb8a5dcfb42d8c10ba1f2f1ac9bd7bf7271cc#n12>.
const OFFSET4: [[i32; 4]; 4] = [[-1, 0, 0, 0], [-2, 0, 0, 1], [-2, 0, 0, 1], [-2, 0, 0, 1]];

/// Loudness offsets for eight subbands, indexed `[sampling_frequency][sb]` ([A2DP] B.8,
/// Table 8.22). Identical to `sbc_enc_as16Offset8` in [IDF] (same file, line 37) and
/// `sbc_offset8` in [BlueZ] (`sbc_tables.h`, line 20).
const OFFSET8: [[i32; 8]; 4] = [
    [-2, 0, 0, 0, 0, 0, 0, 1],
    [-3, 0, 0, 0, 0, 0, 1, 2],
    [-4, 0, 0, 0, 0, 0, 1, 2],
    [-4, 0, 0, 0, 0, 0, 1, 2],
];

/// Filter coefficients `C[i]` for four subbands, `Proto_4_40` ([A2DP] B.8, Table 8.23), read
/// row-wise. [BlueZ] `_sbc_proto_fixed4` (`sbc_tables.h`, line 146) holds the same values
/// with the signs of elements 2 and 7 of every eight flipped, as its comment says.
#[rustfmt::skip]
const PROTO_4_40: [f64; 40] = [
    0.00000000E+00, 5.36548976E-04, 1.49188357E-03, 2.73370904E-03,
    3.83720193E-03, 3.89205149E-03, 1.86581691E-03, -3.06012286E-03,
    1.09137620E-02, 2.04385087E-02, 2.88757392E-02, 3.21939290E-02,
    2.58767811E-02, 6.13245186E-03, -2.88217274E-02, -7.76463494E-02,
    1.35593274E-01, 1.94987841E-01, 2.46636662E-01, 2.81828203E-01,
    2.94315332E-01, 2.81828203E-01, 2.46636662E-01, 1.94987841E-01,
    -1.35593274E-01, -7.76463494E-02, -2.88217274E-02, 6.13245186E-03,
    2.58767811E-02, 3.21939290E-02, 2.88757392E-02, 2.04385087E-02,
    -1.09137620E-02, -3.06012286E-03, 1.86581691E-03, 3.89205149E-03,
    3.83720193E-03, 2.73370904E-03, 1.49188357E-03, 5.36548976E-04,
];

/// Filter coefficients `C[i]` for eight subbands, `Proto_8_80` ([A2DP] B.8, Table 8.24),
/// read row-wise. [BlueZ] `_sbc_proto_fixed8` (`sbc_tables.h`) holds the same values with
/// the signs of elements 4, 13, 14 and 15 of every sixteen flipped, as its comment says.
#[rustfmt::skip]
const PROTO_8_80: [f64; 80] = [
    0.00000000E+00, 1.56575398E-04, 3.43256425E-04, 5.54620202E-04,
    8.23919506E-04, 1.13992507E-03, 1.47640169E-03, 1.78371725E-03,
    2.01182542E-03, 2.10371989E-03, 1.99454554E-03, 1.61656283E-03,
    9.02154502E-04, -1.78805361E-04, -1.64973098E-03, -3.49717454E-03,
    5.65949473E-03, 8.02941163E-03, 1.04584443E-02, 1.27472335E-02,
    1.46525263E-02, 1.59045603E-02, 1.62208471E-02, 1.53184106E-02,
    1.29371806E-02, 8.85757540E-03, 2.92408442E-03, -4.91578024E-03,
    -1.46404076E-02, -2.61098752E-02, -3.90751381E-02, -5.31873032E-02,
    6.79989431E-02, 8.29847578E-02, 9.75753918E-02, 1.11196689E-01,
    1.23264548E-01, 1.33264415E-01, 1.40753505E-01, 1.45389847E-01,
    1.46955068E-01, 1.45389847E-01, 1.40753505E-01, 1.33264415E-01,
    1.23264548E-01, 1.11196689E-01, 9.75753918E-02, 8.29847578E-02,
    -6.79989431E-02, -5.31873032E-02, -3.90751381E-02, -2.61098752E-02,
    -1.46404076E-02, -4.91578024E-03, 2.92408442E-03, 8.85757540E-03,
    1.29371806E-02, 1.53184106E-02, 1.62208471E-02, 1.59045603E-02,
    1.46525263E-02, 1.27472335E-02, 1.04584443E-02, 8.02941163E-03,
    -5.65949473E-03, -3.49717454E-03, -1.64973098E-03, -1.78805361E-04,
    9.02154502E-04, 1.61656283E-03, 1.99454554E-03, 2.10371989E-03,
    2.01182542E-03, 1.78371725E-03, 1.47640169E-03, 1.13992507E-03,
    8.23919506E-04, 5.54620202E-04, 3.43256425E-04, 1.56575398E-04,
];

/// The prototype filter for `m` subbands.
fn proto(m: usize) -> &'static [f64] {
    if m == 4 {
        &PROTO_4_40
    } else {
        &PROTO_8_80
    }
}

/// The analysis matrixing coefficients `M[i][k] = cos((i + 0.5)(k − M/2)π/M)`, `i < M`,
/// `k < 2M`, row-major ([A2DP] B.7.1, Figure 8.5). Computed once per subband count.
fn analysis_matrix(m: usize) -> &'static [f64] {
    static M4: OnceLock<Vec<f64>> = OnceLock::new();
    static M8: OnceLock<Vec<f64>> = OnceLock::new();
    let cell = if m == 4 { &M4 } else { &M8 };
    cell.get_or_init(|| {
        let half = (m / 2) as f64;
        (0..m)
            .flat_map(|i| {
                (0..2 * m)
                    .map(move |k| ((i as f64 + 0.5) * (k as f64 - half) * PI / m as f64).cos())
            })
            .collect()
    })
}

/// Scale factor of a set of subband samples: the smallest `scale_factor` whose
/// `scalefactor = 2^(scale_factor + 1)` ([A2DP] B.6.2) is not below their largest absolute
/// value ([A2DP] B.7.2: "the next higher scale factor value of the maximum absolute
/// value"). The 4-bit field caps it at 15; quantization clips anything beyond.
fn scale_factor(samples: impl Iterator<Item = f64>) -> u8 {
    let peak = samples.fold(0.0f64, |m, s| m.max(s.abs()));
    (0..15u8)
        .find(|&sf| peak <= f64::from(1u32 << (sf + 1)))
        .unwrap_or(15)
}

/// Bit allocation ([A2DP] B.6.3, used unchanged by the encoder per B.7.4) for one
/// allocation group: a single channel in MONO and DUAL_CHANNEL (B.6.3.1), both channels in
/// STEREO and JOINT_STEREO (B.6.3.2). `bitneed` lists the group's subbands in the order the
/// spec hands out the remaining bits: `sb` ascending, and within a subband channel 0 before
/// channel 1. Returns `bits` in the same order.
///
/// Terminates for every bitpool up to 16 bits per entry, which [`SbcEncoder::new`] ensures.
fn allocate(bitneed: &[i32], bitpool: i32) -> Vec<u8> {
    // "Then the maximum bitneed index is searched for."
    let max_bitneed = bitneed.iter().copied().fold(0, i32::max);
    // "Next, an iterative process finds out how many bitslices fit into the bitpool."
    let (mut bitcount, mut slicecount) = (0, 0);
    let mut bitslice = max_bitneed + 1;
    loop {
        bitslice -= 1;
        bitcount += slicecount;
        slicecount = 0;
        for &n in bitneed {
            if n > bitslice + 1 && n < bitslice + 16 {
                slicecount += 1;
            } else if n == bitslice + 1 {
                slicecount += 2;
            }
        }
        if bitcount + slicecount >= bitpool {
            break;
        }
    }
    if bitcount + slicecount == bitpool {
        bitcount += slicecount;
        bitslice -= 1;
    }
    // "Thereafter, bits are distributed until the last bitslice is reached."
    let mut bits: Vec<i32> = bitneed
        .iter()
        .map(|&n| {
            if n < bitslice + 2 {
                0
            } else {
                (n - bitslice).min(16)
            }
        })
        .collect();
    // "The remaining bits are allocated starting at subband 0": first one more bit to the
    // subbands that already have some, or two to those just one slice short ...
    for (b, &n) in bits.iter_mut().zip(bitneed) {
        if bitcount >= bitpool {
            break;
        }
        if (2..16).contains(b) {
            *b += 1;
            bitcount += 1;
        } else if n == bitslice + 1 && bitpool > bitcount + 1 {
            *b = 2;
            bitcount += 2;
        }
    }
    // ... then whatever is left, one bit at a time.
    for b in bits.iter_mut() {
        if bitcount >= bitpool {
            break;
        }
        if *b < 16 {
            *b += 1;
            bitcount += 1;
        }
    }
    bits.into_iter().map(|b| b as u8).collect()
}

/// `bits[ch][sb]` for a frame from its scale factors `[ch][sb]` ([A2DP] B.6.3). The
/// decoder runs the same computation, so it is shared with the tests' decoder.
fn bit_allocation(cfg: &SbcConfig, sf: &[[u8; 8]; 2]) -> [[u8; 8]; 2] {
    let m = usize::from(cfg.subbands);
    let fi = cfg.freq_index();
    // bitneed from the scale factors: SNR takes them as they are; LOUDNESS weighs them with
    // the offset tables (B.6.3.1, identical in B.6.3.2).
    let bitneed = |ch: usize, sb: usize| -> i32 {
        let s = i32::from(sf[ch][sb]);
        match cfg.allocation {
            Allocation::Snr => s,
            Allocation::Loudness if s == 0 => -5,
            Allocation::Loudness => {
                let offset = if m == 4 {
                    OFFSET4[fi][sb]
                } else {
                    OFFSET8[fi][sb]
                };
                let loudness = s - offset;
                if loudness > 0 {
                    loudness / 2
                } else {
                    loudness
                }
            }
        }
    };
    let bitpool = i32::from(cfg.bitpool);
    let mut bits = [[0u8; 8]; 2];
    match cfg.channel_mode {
        ChannelMode::Mono | ChannelMode::DualChannel => {
            for (ch, row) in bits.iter_mut().enumerate().take(cfg.channels()) {
                let need: Vec<i32> = (0..m).map(|sb| bitneed(ch, sb)).collect();
                row[..m].copy_from_slice(&allocate(&need, bitpool));
            }
        }
        ChannelMode::Stereo | ChannelMode::JointStereo => {
            let need: Vec<i32> = (0..m)
                .flat_map(|sb| [bitneed(0, sb), bitneed(1, sb)])
                .collect();
            for (i, b) in allocate(&need, bitpool).into_iter().enumerate() {
                bits[i % 2][i / 2] = b;
            }
        }
    }
    bits
}

/// CRC-8 of a frame ([A2DP] B.6.1.1): generator X^8 + X^4 + X^3 + X^2 + 1, shift register
/// initialised to $0F, fed MSB first with every frame_header bit except the syncword and
/// crc_check (bytes 1 and 2, then the join bits and RFU of a joint stereo frame), followed by
/// all scale factor bits. `tail_bits` counts the bits from byte 4 on. Same circuit as the
/// bitwise loop in [IDF] `EncPacking`
/// <https://github.com/espressif/esp-idf/blob/8c750b088c7cd857d079c0eeb495da199b359461/components/bt/host/bluedroid/external/sbc/encoder/srce/sbc_packing.c#L210>.
fn frame_crc(frame: &[u8], tail_bits: usize) -> u8 {
    let bit = |pos: usize| frame[pos / 8] >> (7 - pos % 8) & 1;
    (8..24)
        .chain(32..32 + tail_bits)
        .fold(0x0F, |crc: u8, pos| {
            let feedback = (crc >> 7) ^ bit(pos);
            (crc << 1) ^ if feedback != 0 { 0x1D } else { 0 }
        })
}

/// MSB-first bit packer ([A2DP] B.3.6: every field is UiMsbf).
struct BitWriter {
    buf: Vec<u8>,
    len: usize,
}

impl BitWriter {
    fn put(&mut self, value: u32, n: u32) {
        for i in (0..n).rev() {
            if self.len.is_multiple_of(8) {
                self.buf.push(0);
            }
            if value >> i & 1 != 0 {
                *self.buf.last_mut().unwrap() |= 0x80 >> (self.len % 8);
            }
            self.len += 1;
        }
    }
}

/// SBC encoder for one stream. Holds the analysis filter history across frames.
#[derive(Clone, Debug, emu_snap::Snap)]
pub struct SbcEncoder {
    cfg: SbcConfig,
    /// Analysis input vector `X` of [A2DP] B.7.1 for each channel, `10 × subbands` values
    /// per channel, channel 0 first; `X[0]` is the newest sample.
    x: Vec<f64>,
}

impl SbcEncoder {
    /// Panics if `cfg` is not a valid SBC configuration ([A2DP] B.5.1).
    pub fn new(cfg: SbcConfig) -> Self {
        cfg.freq_index();
        assert!(
            matches!(cfg.blocks, 4 | 8 | 12 | 16),
            "SBC: invalid block count {}",
            cfg.blocks
        );
        assert!(
            matches!(cfg.subbands, 4 | 8),
            "SBC: invalid subband count {}",
            cfg.subbands
        );
        assert!(
            cfg.bitpool <= cfg.max_bitpool(),
            "SBC: bitpool {} too large",
            cfg.bitpool
        );
        let len = 10 * usize::from(cfg.subbands) * cfg.channels();
        Self {
            cfg,
            x: vec![0.0; len],
        }
    }

    pub fn config(&self) -> &SbcConfig {
        &self.cfg
    }

    /// PCM samples per channel in one frame: `nrof_blocks × nrof_subbands`.
    pub fn samples_per_frame(&self) -> usize {
        usize::from(self.cfg.blocks) * usize::from(self.cfg.subbands)
    }

    /// Bytes per frame ([A2DP] B.9):
    /// `4 + (4·nrof_subbands·nrof_channels)/8 + ⌈nrof_blocks·nrof_channels·bitpool/8⌉` for
    /// MONO and DUAL_CHANNEL, and
    /// `4 + (4·nrof_subbands·nrof_channels)/8 + ⌈(join·nrof_subbands + nrof_blocks·bitpool)/8⌉`
    /// for STEREO (join = 0) and JOINT_STEREO (join = 1).
    pub fn frame_len(&self) -> usize {
        let (m, blocks, bitpool) = (
            usize::from(self.cfg.subbands),
            usize::from(self.cfg.blocks),
            usize::from(self.cfg.bitpool),
        );
        let nch = self.cfg.channels();
        let payload_bits = match self.cfg.channel_mode {
            ChannelMode::Mono | ChannelMode::DualChannel => blocks * nch * bitpool,
            ChannelMode::Stereo => blocks * bitpool,
            ChannelMode::JointStereo => m + blocks * bitpool,
        };
        4 + 4 * m * nch / 8 + payload_bits.div_ceil(8)
    }

    /// Encodes one frame. `pcm` holds exactly `channels × samples_per_frame()` interleaved
    /// samples (left first); the result is exactly `frame_len()` bytes.
    pub fn encode(&mut self, pcm: &[i16]) -> Vec<u8> {
        let cfg = self.cfg;
        let (m, blocks, nch) = (
            usize::from(cfg.subbands),
            usize::from(cfg.blocks),
            cfg.channels(),
        );
        assert_eq!(
            pcm.len(),
            nch * self.samples_per_frame(),
            "SBC: one frame of PCM expected"
        );

        // Analysis filter (B.7.1): subband samples sb[blk][ch][sb], flattened.
        let at = |blk: usize, ch: usize, sb: usize| (blk * nch + ch) * m + sb;
        let mut sb_sample = vec![0.0; blocks * nch * m];
        for blk in 0..blocks {
            for ch in 0..nch {
                let input = (0..m).map(|t| f64::from(pcm[(blk * m + t) * nch + ch]));
                let out = &mut sb_sample[at(blk, ch, 0)..at(blk, ch, 0) + m];
                self.analyze(ch, input, out);
            }
        }

        // Scale factors (B.7.2).
        let mut sf = [[0u8; 8]; 2];
        for ch in 0..nch {
            for sb in 0..m {
                sf[ch][sb] = scale_factor((0..blocks).map(|blk| sb_sample[at(blk, ch, sb)]));
            }
        }

        // Joint stereo (B.7.3): code subband sb as sum and difference when that needs smaller
        // scale factors, the criterion the spec gives as an example. The decoder rebuilds
        // L = S0 + S1 and R = S0 − S1 (B.6.5), so S0 = (L + R)/2 and S1 = (L − R)/2. The last
        // subband is never joined (B.5.1, join[nrof_subbands-1]).
        let mut join = [false; 8];
        if cfg.channel_mode == ChannelMode::JointStereo {
            for sb in 0..m - 1 {
                let (sum, diff): (Vec<f64>, Vec<f64>) = (0..blocks)
                    .map(|blk| {
                        let (l, r) = (sb_sample[at(blk, 0, sb)], sb_sample[at(blk, 1, sb)]);
                        ((l + r) / 2.0, (l - r) / 2.0)
                    })
                    .unzip();
                let (sf_sum, sf_diff) = (
                    scale_factor(sum.iter().copied()),
                    scale_factor(diff.iter().copied()),
                );
                if sf[0][sb] + sf[1][sb] > sf_sum + sf_diff {
                    join[sb] = true;
                    sf[0][sb] = sf_sum;
                    sf[1][sb] = sf_diff;
                    for blk in 0..blocks {
                        sb_sample[at(blk, 0, sb)] = sum[blk];
                        sb_sample[at(blk, 1, sb)] = diff[blk];
                    }
                }
            }
        }

        // Bit allocation (B.7.4 = B.6.3).
        let bits = bit_allocation(&cfg, &sf);

        // Frame header (B.4, Table 8.12; field values B.5.1). crc_check is filled in last.
        let mut w = BitWriter {
            buf: Vec::with_capacity(self.frame_len()),
            len: 0,
        };
        w.put(u32::from(SYNCWORD), 8);
        w.put(cfg.freq_index() as u32, 2);
        w.put(u32::from(cfg.blocks / 4 - 1), 2);
        w.put(cfg.channel_mode as u32, 2);
        w.put(cfg.allocation as u32, 1);
        w.put(u32::from(cfg.subbands == 8), 1);
        w.put(u32::from(cfg.bitpool), 8);
        w.put(0, 8);
        if cfg.channel_mode == ChannelMode::JointStereo {
            // join[0..nrof_subbands-1], then the RFU bit (always 0, as join[m-1] is).
            for &j in &join[..m] {
                w.put(u32::from(j), 1);
            }
        }
        // Scale factors (Table 8.13).
        for row in &sf[..nch] {
            for &s in &row[..m] {
                w.put(u32::from(s), 4);
            }
        }
        let crc_bits = w.len - 32;

        // Quantization (B.7.5):
        // quantized = ⌊((sb_sample/scalefactor + 1.0)·levels)/2.0⌋, levels = 2^bits − 1,
        // and audio samples in block, channel, subband order (Table 8.14).
        for blk in 0..blocks {
            for ch in 0..nch {
                for sb in 0..m {
                    let nbits = u32::from(bits[ch][sb]);
                    if nbits == 0 {
                        continue;
                    }
                    let levels = f64::from((1u32 << nbits) - 1);
                    let scalefactor = f64::from(1u32 << (sf[ch][sb] + 1));
                    let q =
                        ((sb_sample[at(blk, ch, sb)] / scalefactor + 1.0) * levels / 2.0).floor();
                    w.put(q.clamp(0.0, levels) as u32, nbits);
                }
            }
        }
        // Padding to a whole byte (Table 8.15) is implicit: the last byte starts zeroed.
        let mut frame = w.buf;
        frame[3] = frame_crc(&frame, crc_bits);
        debug_assert_eq!(frame.len(), self.frame_len());
        frame
    }

    /// One block of the analysis filter for channel `ch` ([A2DP] B.7.1, Figure 8.5):
    /// `input` yields `M` new PCM samples in time order, `out` receives `M` subband samples.
    fn analyze(&mut self, ch: usize, input: impl Iterator<Item = f64>, out: &mut [f64]) {
        let m = out.len();
        let l = 10 * m;
        let c = proto(m);
        let x = &mut self.x[ch * l..(ch + 1) * l];
        // "Input M New Audio Samples": for i = L−1 down to M, X[i] = X[i−M]; then for
        // i = M−1 down to 0, X[i] = next_input_audio_sample (the oldest new sample lands in
        // X[M−1]).
        x.copy_within(0..l - m, m);
        for (t, s) in input.enumerate() {
            x[m - 1 - t] = s;
        }
        // "Windowing" Z[i] = C[i]·X[i] and "Partial Calculation" Y[k] = Σ_{j<5} Z[k + 2M·j].
        let mut y = [0.0; 16];
        for (k, yk) in y.iter_mut().enumerate().take(2 * m) {
            *yk = (0..5).map(|j| k + 2 * m * j).map(|i| c[i] * x[i]).sum();
        }
        // "Matrixing" S[i] = Σ_k M[i][k]·Y[k].
        let mat = analysis_matrix(m);
        for (i, s) in out.iter_mut().enumerate() {
            *s = mat[i * 2 * m..(i + 1) * 2 * m]
                .iter()
                .zip(&y)
                .map(|(a, b)| a * b)
                .sum();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(
        sample_rate: u32,
        channel_mode: ChannelMode,
        blocks: u8,
        subbands: u8,
        allocation: Allocation,
        bitpool: u8,
    ) -> SbcConfig {
        SbcConfig {
            sample_rate,
            channel_mode,
            blocks,
            subbands,
            allocation,
            bitpool,
        }
    }

    /// The common high-quality A2DP setting: 44.1 kHz, 16 blocks, 8 subbands, loudness,
    /// bitpool 53.
    fn hq(mode: ChannelMode) -> SbcConfig {
        cfg(44100, mode, 16, 8, Allocation::Loudness, 53)
    }

    /// CRC as the Bluedroid decoder computes it, nibble-wise with its own table, a separate
    /// implementation from the encoder's bitwise shift register:
    /// `OI_SBC_CalculateChecksum` and `crc8_narrow` in [IDF]
    /// <https://github.com/espressif/esp-idf/blob/8c750b088c7cd857d079c0eeb495da199b359461/components/bt/host/bluedroid/external/sbc/decoder/srce/framing.c#L59>.
    fn decoder_crc(data: &[u8], subbands: usize, channels: usize, joint: bool) -> u8 {
        const CRC8_NARROW: [u8; 16] = [
            0x00, 0x1d, 0x3a, 0x27, 0x74, 0x69, 0x4e, 0x53, 0xe8, 0xf5, 0xd2, 0xcf, 0x9c, 0x81,
            0xa6, 0xbb,
        ];
        let top4 = |crc: u8, next: u8| (crc << 4) ^ CRC8_NARROW[usize::from((crc ^ next) >> 4)];
        let byte = |crc: u8, next: u8| {
            let crc = top4(crc, next);
            (crc << 4) ^ CRC8_NARROW[usize::from(((crc >> 4) ^ next) & 0xf)]
        };
        let mut count = subbands * channels / 2 + 4;
        if joint && subbands == 8 {
            count += 1;
        }
        let mut crc = 0x0f;
        for (i, &d) in data.iter().enumerate().take(count).skip(1) {
            if i != 3 {
                crc = byte(crc, d);
            }
        }
        if joint && subbands == 4 {
            crc = top4(crc, data[count]);
        }
        crc
    }

    /// MSB-first bit reader.
    struct BitReader<'a> {
        data: &'a [u8],
        pos: usize,
    }

    impl BitReader<'_> {
        fn get(&mut self, n: u32) -> u32 {
            (0..n).fold(0, |v, _| {
                let b = self.data[self.pos / 8] >> (7 - self.pos % 8) & 1;
                self.pos += 1;
                v << 1 | u32::from(b)
            })
        }
    }

    /// A minimal SBC decoder written from [A2DP] B.6: header, CRC, bit allocation,
    /// reconstruction (B.6.4), joint processing (B.6.5) and the synthesis filter (B.6.6,
    /// Figure 8.3).
    struct Decoder {
        /// Synthesis vector `V` per channel, `20 × subbands` values each.
        v: Vec<f64>,
    }

    impl Decoder {
        /// Decodes one frame into interleaved samples (not rounded to integers).
        fn decode(&mut self, frame: &[u8]) -> (SbcConfig, Vec<f64>) {
            let mut r = BitReader {
                data: frame,
                pos: 0,
            };
            assert_eq!(r.get(8), u32::from(SYNCWORD));
            let sample_rate = [16000, 32000, 44100, 48000][r.get(2) as usize];
            let blocks = [4u8, 8, 12, 16][r.get(2) as usize];
            let channel_mode = [
                ChannelMode::Mono,
                ChannelMode::DualChannel,
                ChannelMode::Stereo,
                ChannelMode::JointStereo,
            ][r.get(2) as usize];
            let allocation = [Allocation::Loudness, Allocation::Snr][r.get(1) as usize];
            let subbands = [4u8, 8][r.get(1) as usize];
            let bitpool = r.get(8) as u8;
            let crc = r.get(8) as u8;
            let c = cfg(
                sample_rate,
                channel_mode,
                blocks,
                subbands,
                allocation,
                bitpool,
            );
            let (m, blocks, nch) = (usize::from(subbands), usize::from(blocks), c.channels());
            let joint = channel_mode == ChannelMode::JointStereo;
            assert_eq!(crc, decoder_crc(frame, m, nch, joint), "CRC mismatch");
            assert_eq!(frame.len(), SbcEncoder::new(c).frame_len());

            let join: Vec<bool> = if joint {
                (0..m).map(|_| r.get(1) == 1).collect()
            } else {
                vec![false; m]
            };
            let mut sf = [[0u8; 8]; 2];
            for row in &mut sf[..nch] {
                for s in &mut row[..m] {
                    *s = r.get(4) as u8;
                }
            }
            let bits = bit_allocation(&c, &sf);

            if self.v.is_empty() {
                self.v = vec![0.0; 2 * 20 * m];
            }
            let mut out = vec![0.0; blocks * m * nch];
            for blk in 0..blocks {
                // B.6.4: sb_sample = scalefactor·((audio_sample·2 + 1)/levels − 1).
                let mut s = [[0.0f64; 8]; 2];
                for ch in 0..nch {
                    for sb in 0..m {
                        let n = u32::from(bits[ch][sb]);
                        if n > 0 {
                            let levels = f64::from((1u32 << n) - 1);
                            let q = f64::from(r.get(n));
                            let scalefactor = f64::from(1u32 << (sf[ch][sb] + 1));
                            s[ch][sb] = scalefactor * ((q * 2.0 + 1.0) / levels - 1.0);
                        }
                    }
                }
                // B.6.5, literally: the second line uses the updated first channel.
                for sb in 0..m {
                    if joint && join[sb] {
                        s[0][sb] += s[1][sb];
                        s[1][sb] = s[0][sb] - 2.0 * s[1][sb];
                    }
                }
                for ch in 0..nch {
                    let pcm = self.synthesize(ch, &s[ch][..m]);
                    for (t, p) in pcm.into_iter().enumerate() {
                        out[(blk * m + t) * nch + ch] = p;
                    }
                }
            }
            assert!(
                r.pos.div_ceil(8) == frame.len(),
                "frame length and payload disagree"
            );
            (c, out)
        }

        /// One block of the synthesis filter (Figure 8.3).
        fn synthesize(&mut self, ch: usize, s: &[f64]) -> Vec<f64> {
            let m = s.len();
            let v = &mut self.v[ch * 20 * m..(ch + 1) * 20 * m];
            // Shifting: for i = 20M−1 down to 2M, V[i] = V[i−2M].
            v.copy_within(0..18 * m, 2 * m);
            // Matrixing: V[k] = Σ_i N[k][i]·S[i], N[k][i] = cos((i + 0.5)(k + M/2)π/M).
            for (k, vk) in v.iter_mut().enumerate().take(2 * m) {
                let n = |i: usize| {
                    ((i as f64 + 0.5) * (k as f64 + (m / 2) as f64) * PI / m as f64).cos()
                };
                *vk = s.iter().enumerate().map(|(i, si)| n(i) * si).sum();
            }
            // Build U: U[2M·i + j] = V[4M·i + j], U[2M·i + M + j] = V[4M·i + 3M + j].
            let mut u = vec![0.0; 10 * m];
            for i in 0..5 {
                for j in 0..m {
                    u[2 * m * i + j] = v[4 * m * i + j];
                    u[2 * m * i + m + j] = v[4 * m * i + 3 * m + j];
                }
            }
            // Window W[i] = U[i]·D[i], D = the prototype multiplied by −M (−4 or −8), and
            // X[j] = Σ_{i<10} W[j + M·i].
            let d = proto(m);
            (0..m)
                .map(|j| {
                    (0..10)
                        .map(|i| j + m * i)
                        .map(|i| u[i] * d[i] * -(m as f64))
                        .sum()
                })
                .collect()
        }
    }

    fn sine(freq: f64, rate: u32, amp: f64, n: usize) -> Vec<f64> {
        (0..n)
            .map(|i| amp * (2.0 * PI * freq * i as f64 / f64::from(rate)).sin())
            .collect()
    }

    /// Goertzel power of `x` at `freq`.
    fn goertzel(x: &[f64], freq: f64, rate: u32) -> f64 {
        let w = 2.0 * PI * freq / f64::from(rate);
        let (mut s1, mut s2) = (0.0, 0.0);
        for &v in x {
            let s0 = v + 2.0 * w.cos() * s1 - s2;
            s2 = s1;
            s1 = s0;
        }
        s1 * s1 + s2 * s2 - 2.0 * w.cos() * s1 * s2
    }

    fn rms(x: &[f64]) -> f64 {
        (x.iter().map(|v| v * v).sum::<f64>() / x.len() as f64).sqrt()
    }

    /// Encodes per-channel signals frame by frame and decodes them again; returns the
    /// decoded channels.
    fn round_trip(c: SbcConfig, channels: &[Vec<f64>]) -> Vec<Vec<f64>> {
        let mut enc = SbcEncoder::new(c);
        let mut dec = Decoder { v: Vec::new() };
        let (n, spf, nch) = (channels[0].len(), enc.samples_per_frame(), c.channels());
        let mut out = vec![Vec::with_capacity(n); nch];
        for f in 0..n / spf {
            let pcm: Vec<i16> = (0..spf * nch)
                .map(|i| channels[i % nch][f * spf + i / nch].round() as i16)
                .collect();
            let frame = enc.encode(&pcm);
            assert_eq!(frame.len(), enc.frame_len());
            let (dc, samples) = dec.decode(&frame);
            assert_eq!(dc, c);
            for (i, s) in samples.into_iter().enumerate() {
                out[i % nch].push(s);
            }
        }
        out
    }

    /// Normalised correlation of `input` with `output` delayed by `lag` samples.
    fn correlation(input: &[f64], output: &[f64], lag: usize) -> f64 {
        let n = output.len() - lag;
        let (a, b) = (&input[..n], &output[lag..]);
        a.iter().zip(b).map(|(x, y)| x * y).sum::<f64>() / (rms(a) * rms(b) * n as f64)
    }

    /// The delay of the analysis and synthesis filter banks together, `L − M + 1` samples
    /// (`L = 10·M`), as measured by `filter_bank_delay`.
    fn delay(c: &SbcConfig) -> usize {
        9 * usize::from(c.subbands) + 1
    }

    /// Test 1: frame length by the B.9 formula and the fixed header bytes.
    #[test]
    fn header_and_frame_len() {
        // JOINT_STEREO: 4 + (4·8·2)/8 + ⌈(8 + 16·53)/8⌉ = 4 + 8 + 107.
        // STEREO:       4 + (4·8·2)/8 + ⌈(16·53)/8⌉     = 4 + 8 + 106.
        // Header byte 1 = sampling_frequency %10 (44.1), blocks %11 (16), channel_mode
        // %11 / %10, allocation_method %0 (loudness), subbands %1 (8).
        for (mode, len, byte1) in [
            (ChannelMode::JointStereo, 119, 0xBD),
            (ChannelMode::Stereo, 118, 0xB9),
        ] {
            let mut enc = SbcEncoder::new(hq(mode));
            assert_eq!(enc.frame_len(), len);
            assert_eq!(enc.samples_per_frame(), 128);
            let pcm: Vec<i16> = sine(440.0, 44100, 8000.0, 256)
                .iter()
                .map(|&v| v as i16)
                .collect();
            let frame = enc.encode(&pcm);
            assert_eq!(frame.len(), len);
            assert_eq!(&frame[..3], &[0x9C, byte1, 53]);
            let joint = mode == ChannelMode::JointStereo;
            let tail = if joint { 8 } else { 0 } + 4 * 8 * 2;
            assert_eq!(frame[3], frame_crc(&frame, tail));
        }
        // Mono and dual channel use nrof_channels·bitpool bits per block.
        let mono = SbcEncoder::new(cfg(48000, ChannelMode::Mono, 8, 4, Allocation::Snr, 31));
        assert_eq!(mono.frame_len(), 4 + 2 + 31); // ⌈8·31/8⌉
        let dual = SbcEncoder::new(cfg(
            32000,
            ChannelMode::DualChannel,
            12,
            8,
            Allocation::Loudness,
            35,
        ));
        assert_eq!(dual.frame_len(), 4 + 8 + 105); // ⌈12·2·35/8⌉
        let js4 = SbcEncoder::new(cfg(
            16000,
            ChannelMode::JointStereo,
            4,
            4,
            Allocation::Loudness,
            33,
        ));
        assert_eq!(js4.frame_len(), 4 + 4 + 17); // ⌈(4 + 4·33)/8⌉
    }

    /// Test 2: a 1 kHz sine survives encode and decode.
    #[test]
    fn round_trip_sine() {
        let configs = [
            hq(ChannelMode::JointStereo),
            hq(ChannelMode::Stereo),
            cfg(48000, ChannelMode::Mono, 8, 4, Allocation::Snr, 31),
            cfg(
                32000,
                ChannelMode::DualChannel,
                12,
                8,
                Allocation::Loudness,
                35,
            ),
            cfg(16000, ChannelMode::JointStereo, 4, 4, Allocation::Snr, 33),
        ];
        for c in configs {
            let n = 128 * 60;
            let input = sine(1000.0, c.sample_rate, 16000.0, n);
            let out = round_trip(c, &vec![input.clone(); c.channels()]);
            for ch in &out {
                // Skip the filter bank's start-up, then compare.
                let tail = &ch[1024..];
                let (p1, p3) = (
                    goertzel(tail, 1000.0, c.sample_rate),
                    goertzel(tail, 3000.0, c.sample_rate),
                );
                assert!(p1 > 1e4 * p3, "{c:?}: 1 kHz {p1:e} vs 3 kHz {p3:e}");
                let ratio = rms(tail) / rms(&input[1024..]);
                assert!((0.7..1.3).contains(&ratio), "{c:?}: RMS ratio {ratio}");
                // Aligned, the output follows the input closely and with the same sign.
                let corr = correlation(&input, ch, delay(&c));
                assert!(corr > 0.99, "{c:?}: correlation {corr}");
            }
        }
    }

    /// Noise has a single best alignment, which gives the filter banks' delay; the output
    /// matches the input there with the same sign.
    #[test]
    fn filter_bank_delay() {
        let mut seed = 1u32;
        let noise: Vec<f64> = (0..128 * 40)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                f64::from((seed >> 16) as i16 >> 2)
            })
            .collect();
        for c in [
            hq(ChannelMode::JointStereo),
            cfg(48000, ChannelMode::Mono, 8, 4, Allocation::Snr, 31),
        ] {
            let out = round_trip(c, &vec![noise.clone(); c.channels()]);
            let (lag, corr) = (0..200)
                .map(|lag| {
                    (
                        lag,
                        correlation(&noise, &out[0][..out[0].len() - 200 + lag], lag),
                    )
                })
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .unwrap();
            assert_eq!(lag, delay(&c), "{c:?}: correlation {corr}");
            assert!(corr > 0.95, "{c:?}: correlation {corr}");
        }
    }

    /// Joint stereo keeps the channels apart: different tones on left and right come out on
    /// their own side.
    #[test]
    fn joint_stereo_separates_channels() {
        let c = hq(ChannelMode::JointStereo);
        let n = 128 * 40;
        let left = sine(1000.0, 44100, 12000.0, n);
        let right: Vec<f64> = sine(1000.0, 44100, 9000.0, n)
            .iter()
            .zip(sine(5000.0, 44100, 6000.0, n))
            .map(|(a, b)| a + b)
            .collect();
        let out = round_trip(c, &[left, right]);
        let (l, r) = (&out[0][1024..], &out[1][1024..]);
        let p = |x: &[f64], f| goertzel(x, f, 44100);
        assert!(
            p(l, 1000.0) > 1e3 * p(l, 5000.0),
            "5 kHz leaked into the left channel"
        );
        assert!(
            p(r, 5000.0) > 0.2 * p(r, 1000.0),
            "5 kHz missing on the right"
        );
        let ratio = (p(l, 1000.0) / p(r, 1000.0)).sqrt();
        assert!((ratio - 12.0 / 9.0).abs() < 0.05, "1 kHz balance {ratio}");
    }

    /// Test 3: the CRC as a decoder checks it, in every channel mode and both subband counts
    /// (joint stereo with four subbands ends the CRC on a nibble), and a flipped scale factor
    /// bit is caught.
    #[test]
    fn crc_as_decoder_checks_it() {
        for mode in [
            ChannelMode::Mono,
            ChannelMode::DualChannel,
            ChannelMode::Stereo,
            ChannelMode::JointStereo,
        ] {
            for subbands in [4, 8] {
                let c = cfg(
                    44100,
                    mode,
                    16,
                    subbands,
                    Allocation::Loudness,
                    2 * subbands,
                );
                let mut enc = SbcEncoder::new(c);
                let nch = c.channels();
                let input = sine(700.0, 44100, 20000.0, enc.samples_per_frame());
                let pcm: Vec<i16> = (0..input.len() * nch)
                    .map(|i| (input[i / nch] / (1 + i % nch) as f64) as i16)
                    .collect();
                let mut frame = enc.encode(&pcm);
                let m = usize::from(subbands);
                let joint = mode == ChannelMode::JointStereo;
                assert_eq!(frame[3], decoder_crc(&frame, m, nch, joint), "{c:?}");
                // Last scale factor bit, the last bit the CRC covers.
                let last = 32 + if joint { m } else { 0 } + 4 * m * nch - 1;
                frame[last / 8] ^= 0x80 >> (last % 8);
                assert_ne!(frame[3], decoder_crc(&frame, m, nch, joint), "{c:?}");
            }
        }
    }

    /// Silence costs nothing: every scale factor is 0 and the payload is all bits at
    /// mid-scale, yet the frame keeps its full length.
    #[test]
    fn silence() {
        let mut enc = SbcEncoder::new(hq(ChannelMode::JointStereo));
        let frame = enc.encode(&[0; 256]);
        assert_eq!(frame.len(), 119);
        assert!(
            frame[4..13].iter().all(|&b| b == 0),
            "join bits and scale factors"
        );
    }

    /// Typos in the prototype tables would break their symmetry |C[i]| = |C[L−i]|.
    #[test]
    fn proto_tables_symmetric() {
        for c in [&PROTO_4_40[..], &PROTO_8_80[..]] {
            for i in 1..c.len() {
                assert_eq!(c[i].abs(), c[c.len() - i].abs(), "index {i}");
            }
        }
    }

    /// The allocation hands out exactly the bitpool when there is enough need.
    #[test]
    fn allocation_fills_bitpool() {
        let c = hq(ChannelMode::Stereo);
        let sf = [[9, 8, 7, 6, 5, 4, 3, 2], [9, 9, 8, 7, 5, 4, 2, 1]];
        let bits = bit_allocation(&c, &sf);
        let total: u32 = bits.iter().flatten().map(|&b| u32::from(b)).sum();
        assert_eq!(total, 53);
        assert!(bits.iter().flatten().all(|&b| b <= 16));
    }
}
