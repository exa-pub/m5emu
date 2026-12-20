//! BR/EDR legacy security functions built on SAFER+: `Ar`, `A'r`, E1, E21, E22 and E3.
//!
//! Source: Bluetooth Core Specification v5.4, Vol 2 Part H "Security Specification", section 6
//! "The authentication and key-generating functions", read from the SIG's HTML edition
//! (publication date 2023-01-31):
//! <https://www.bluetooth.com/wp-content/uploads/Files/Specification/HTML/Core-54/out/en/br-edr-controller/security-specification.html>
//! (sha256 `07bfaac465a645218436e0855b24c0f22eac92303e864f9fc24940c4c4af8dcd` as fetched 2026-12-19).
//! The tests use the official vectors of Vol 2 Part G "Sample Data", section 10 "Encryption key
//! sample data":
//! <https://www.bluetooth.com/wp-content/uploads/Files/Specification/HTML/Core-54/out/en/br-edr-controller/sample-data.html>
//! (sha256 `4c129f1b0a991b4c0a9a7bb91a066e0ba45ec27369310d23b4253aed1f8af6b6`).
//!
//! # Byte order
//!
//! Every array here is indexed by octet number as the specification defines it (Part H §4.1:
//! "octet i of a binary sequence X is X\[i\]. Bit 0 of X is the LSB"): index 0 is the least
//! significant octet. This is the order in which the octets travel in LMP PDUs (BD_ADDR, IN_RAND,
//! AU_RAND, COMB_KEY and SRES are sent least significant octet first), and it is also the order of
//! the Part G §10 sample data, which is "written with the least significant byte at the leftmost
//! position". The sample strings therefore map onto these arrays left to right, without reversal.
//! A BD_ADDR printed for people as `AA:BB:CC:DD:EE:FF` is most significant octet first, so its
//! array here is `[0xFF, 0xEE, 0xDD, 0xCC, 0xBB, 0xAA]`.

/// `e(i) = (45^i mod 257) mod 256`, Part H §6.2.2 (EQ 0); `e(128) = 256 mod 256 = 0`.
const EXP: [u8; 256] = {
    let mut t = [0u8; 256];
    let (mut x, mut i) = (1u32, 0);
    while i < 256 {
        t[i] = x as u8; // x is in 1..=256, and 256 truncates to 0 as "mod 256" demands
        x = x * 45 % 257;
        i += 1;
    }
    t
};

/// `l(i) = j` such that `i = e(j)`, Part H §6.2.2.
const LOG: [u8; 256] = {
    let mut t = [0u8; 256];
    let mut i = 0;
    while i < 256 {
        t[EXP[i] as usize] = i as u8;
        i += 1;
    }
    t
};

/// Bias vectors `B_p[i] = ((45^((45^(17p+i+1) mod 257)) mod 257) mod 256)` for p = 2..=17,
/// Part H §6.2.3 (EQ 17); index 0 holds `B_2`. Since 45 generates the multiplicative group mod
/// 257 (order 256), exponents reduce mod 256 and `45^256 = 45^0`, so `B_p[i] = e(e(17p+i+1))`.
const BIAS: [[u8; 16]; 16] = {
    let mut b = [[0u8; 16]; 16];
    let mut p = 2;
    while p <= 17 {
        let mut i = 0;
        while i < 16 {
            b[p - 2][i] = EXP[EXP[(17 * p + i + 1) % 256] as usize];
            i += 1;
        }
        p += 1;
    }
    b
};

/// The SAFER+ byte permutation of Part H Figure 6.2: output position `i` takes input position
/// `PERM[i]` ("position 8 is mapped on position 0 (leftmost), position 11 is mapped on position 1").
const PERM: [usize; 16] = [8, 11, 12, 15, 2, 1, 6, 5, 10, 9, 14, 13, 0, 7, 4, 3];

/// Lanes 0, 3, 4, 7, 8, 11, 12, 15 take the odd round key by XOR and go through `e`; the others
/// take it by addition mod 256 and go through `l` (Part H Figure 6.2).
const fn xor_lane(i: usize) -> bool {
    matches!(i % 4, 0 | 3)
}

/// Combines `b` into `a` with XOR on the XOR lanes and addition mod 256 on the others: how
/// `K_{2r-1}`, `K_17` and (for `A'r`) the round 1 input are applied in Figure 6.2.
fn mix(a: &mut [u8; 16], b: &[u8; 16]) {
    for (i, (x, y)) in a.iter_mut().zip(b).enumerate() {
        *x = if xor_lane(i) {
            *x ^ y
        } else {
            x.wrapping_add(*y)
        };
    }
}

/// The 17 SAFER+ subkeys `K_1..K_17` (index 0 is `K_1`), Part H §6.2.3 and Figure 6.3: the key
/// is extended by a 17th octet, the XOR of all 16; before each later subkey every octet is rotated
/// left by 3 bits, and `K_p` is octets `p-1, p, ...` (mod 17) plus `B_p` octet-wise mod 256.
fn round_keys(key: &[u8; 16]) -> [[u8; 16]; 17] {
    let mut reg = [0u8; 17];
    reg[..16].copy_from_slice(key);
    reg[16] = key.iter().fold(0, |a, b| a ^ b);
    let mut keys = [*key; 17];
    for p in 1..17 {
        reg.iter_mut().for_each(|b| *b = b.rotate_left(3));
        for i in 0..16 {
            keys[p][i] = reg[(p + i) % 17].wrapping_add(BIAS[p - 1][i]);
        }
    }
    keys
}

fn safer(key: &[u8; 16], input: &[u8; 16], prime: bool) -> [u8; 16] {
    let k = round_keys(key);
    let mut x = *input;
    for r in 0..8 {
        if prime && r == 2 {
            mix(&mut x, input); // A'r: the round 1 input is added to the round 3 input
        }
        let (k1, k2) = (&k[2 * r], &k[2 * r + 1]);
        for i in 0..16 {
            x[i] = if xor_lane(i) {
                EXP[(x[i] ^ k1[i]) as usize].wrapping_add(k2[i])
            } else {
                LOG[x[i].wrapping_add(k1[i]) as usize] ^ k2[i]
            };
        }
        // Four layers of PHT(x, y) = (2x + y, x + y) mod 256 with the permutation between them.
        for layer in 0..4 {
            if layer > 0 {
                x = PERM.map(|j| x[j]);
            }
            for j in (0..16).step_by(2) {
                let (a, b) = (x[j], x[j + 1]);
                x[j] = a.wrapping_mul(2).wrapping_add(b);
                x[j + 1] = a.wrapping_add(b);
            }
        }
    }
    mix(&mut x, &k[16]);
    x
}

/// `Ar(k, x)`: SAFER+ encryption of `input` under `key`, 8 rounds (Part H §6.2).
pub fn ar(key: &[u8; 16], input: &[u8; 16]) -> [u8; 16] {
    safer(key, input, false)
}

/// `A'r(k, x)`: `Ar` with "the input of round 1 added to the input of round 3" (Part H §6.2),
/// using the same XOR/addition lane pattern as the round keys (Figure 6.2, "Only for A'r in
/// round 3").
pub fn ar_prime(key: &[u8; 16], input: &[u8; 16]) -> [u8; 16] {
    safer(key, input, true)
}

/// `Hash(K, I1, I2, L) = A'r(K~, E(I2, L) +16 (Ar(K, I1) xor16 I1))`, Part H §6.1 (EQ 13), where
/// `E` repeats the `L`-octet `I2` cyclically to 16 octets (EQ 14) and `K~` is the offset key of
/// (EQ 15).
fn hash(key: &[u8; 16], i1: &[u8; 16], i2: &[u8]) -> [u8; 16] {
    const OFFSET: [u8; 8] = [233, 229, 223, 193, 179, 167, 149, 131];
    // (EQ 15): octets 0..7 add on even and XOR on odd indices, octets 8..15 the other way round.
    let key2: [u8; 16] = core::array::from_fn(|i| {
        let c = OFFSET[i % 8];
        if (i < 8) == (i % 2 == 0) {
            key[i].wrapping_add(c)
        } else {
            key[i] ^ c
        }
    });
    let a = ar(key, i1);
    let x: [u8; 16] = core::array::from_fn(|i| i2[i % i2.len()].wrapping_add(a[i] ^ i1[i]));
    ar_prime(&key2, &x)
}

/// E1, the legacy authentication function, Part H §6.1 (EQ 12, 13, 16):
/// `SRES = Hash(K, RAND, address, 6)[0..3]` and `ACO = Hash(K, RAND, address, 6)[4..15]`.
///
/// `key` is the current link key, `rand` is AU_RAND, `address` is the claimant's BD_ADDR
/// (BD_ADDR_B in Part H §5), all least significant octet first. Returns `(SRES, ACO)` in the same
/// order: SRES as carried by LMP_SRES, ACO as the COF that E3 takes afterwards.
pub fn e1(key: &[u8; 16], rand: &[u8; 16], address: &[u8; 6]) -> ([u8; 4], [u8; 12]) {
    let h = hash(key, rand, address);
    let (sres, aco) = h.split_at(4);
    (sres.try_into().unwrap(), aco.try_into().unwrap())
}

/// E21, the unit/combination key function, Part H §6.3 (EQ 18, 19):
/// `E21(RAND, address) = A'r(X, Y)` with `X = RAND xor (6 * 2^120)` (octet 15 XOR 6) and
/// `Y = (address || address || address)[127:0]` (the address repeated from octet 0).
///
/// For a combination key each device calls this with its own LK_RAND and its own BD_ADDR
/// (Part H §3.2.4); arrays are least significant octet first.
pub fn e21(rand: &[u8; 16], address: &[u8; 6]) -> [u8; 16] {
    let mut x = *rand;
    x[15] ^= 6;
    let y: [u8; 16] = core::array::from_fn(|i| address[i % 6]);
    ar_prime(&x, &y)
}

/// E22, the initialization key (Kinit) function, Part H §6.3 (EQ 20, 21, 22):
/// `PIN' = the L' least significant octets of (BD_ADDR || PIN)` with `L' = min(16, L + 6)`, then
/// `E22 = A'r(X, Y)` with `X = (PIN' || PIN' || ...)[127:0]` and `Y = RAND xor (L' * 2^120)`.
/// "The augmentation shall always start with the least significant octet of the address
/// immediately following the most significant octet of the PIN" (§6.3), so `PIN'` is the `L`
/// PIN octets followed by `address[0..L'-L]`.
///
/// `rand` is IN_RAND as carried by LMP_IN_RAND, `address` is least significant octet first.
/// `pin` is the PIN as the host gives it in HCI_PIN_Code_Request_Reply (Vol 4 Part E §7.1.12, a
/// string parameter): its first octet is taken as octet 0, the least significant one. It must be
/// 1 to 16 octets long; 16 octets leave no room for the address (the case of the Part G §10.3
/// vectors and of K_temp).
///
/// Whose BD_ADDR: Part H §3.2.1 "Generation of initialization key, Kinit" states: "When the
/// initialization key is generated, the PIN is augmented with the BD_ADDR. If one device has a
/// fixed PIN the BD_ADDR of the other device shall be used. If both devices have a variable PIN
/// the BD_ADDR of the device that received IN_RAND shall be used. If both devices have a fixed PIN
/// they cannot be paired." LMP (Vol 2 Part C §4.2.2.1, §4.2.2.2) spells this out per sequence:
/// a responder with a variable PIN accepts and "Both devices shall then calculate Kinit based on
/// the BD_ADDR of the responder"; a responder with a fixed PIN answers with its own LMP_IN_RAND
/// and "Both sides shall then calculate Kinit based on the last IN_RAND and the BD_ADDR of the
/// initiator". In both cases it is the address of the device that received the (last) IN_RAND.
///
/// # Panics
///
/// If `pin` is empty or longer than 16 octets.
pub fn e22(rand: &[u8; 16], pin: &[u8], address: &[u8; 6]) -> [u8; 16] {
    let l = pin.len();
    assert!((1..=16).contains(&l), "PIN must be 1..=16 octets, got {l}");
    let l2 = (l + 6).min(16);
    let pin2: Vec<u8> = pin.iter().chain(address).take(l2).copied().collect();
    let x: [u8; 16] = core::array::from_fn(|i| pin2[i % l2]);
    let mut y = *rand;
    y[15] ^= l2 as u8;
    ar_prime(&x, &y)
}

/// E3, the encryption key function, Part H §6.4 (EQ 23): `K_enc = Hash(K, RAND, COF, 12)`.
///
/// `key` is the current link key, `rand` is EN_RAND, and `cof` is the ACO of the last E1 or,
/// for a temporary link key, `BD_ADDR || BD_ADDR` of the Central (Part H §3.2, EQ 3); all least
/// significant octet first. The result is the full 128-bit key before E0 shortens it (§4.5).
pub fn e3(key: &[u8; 16], rand: &[u8; 16], cof: &[u8; 12]) -> [u8; 16] {
    hash(key, rand, cof)
}

#[cfg(test)]
mod tests {
    //! Vectors from Core v5.4 Vol 2 Part G §10 (URL in the module docs). The sample data is
    //! printed least significant octet first, which is this module's array order, so each hex
    //! string is parsed left to right without reversal.
    use super::*;

    fn hex<const N: usize>(s: &str) -> [u8; N] {
        hex_vec(s).try_into().unwrap()
    }

    fn hex_vec(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn tables_follow_the_formulas() {
        assert_eq!(
            (EXP[0], EXP[1], EXP[2], EXP[128]),
            (1, 45, (45 * 45 % 257) as u8, 0)
        );
        assert!((0..256).all(|i| LOG[EXP[i] as usize] as usize == i));
    }

    #[test]
    fn round_keys_match_part_g() {
        // §10.1 first test (key 0) and second test (key 159d..).
        let k = round_keys(&[0; 16]);
        assert_eq!(k[1], hex("4697b1baa3b7100ac537b3c95a28ac64"));
        assert_eq!(k[8], hex("7dadb2efc287ce75061302904f2e7233"));
        assert_eq!(k[16], hex("884697b1baa3b7100ac537b3c95a28ac"));
        let k = round_keys(&hex("159dd9f43fc3d328efba0cd8a861fa57"));
        assert_eq!(k[1], hex("326558b3c15551899a97790e65ff669e"));
        assert_eq!(k[11], hex("ab5ce3f5c887d0f49b87e0d380e12f47"));
        assert_eq!(k[16], hex("cf5b348aaee27ae332b4f1bfa10289a6"));
    }

    #[test]
    fn ar_matches_part_g() {
        // In §10.1 test 1 (rand = address = 0) the A'r input ("round 1" of the second half)
        // equals Ar(0, 0).
        assert_eq!(
            ar(&[0; 16], &[0; 16]),
            hex("158ffe43352085e8a5ec7a88e1ff2ba8")
        );
        // §10.1 test 2: the A'r input is E(address, 6) +16 (Ar(K, RAND) xor16 RAND).
        let (key, rand) = (
            hex::<16>("159dd9f43fc3d328efba0cd8a861fa57"),
            hex::<16>("bc3f30689647c8d7c5a03ca80a91eceb"),
        );
        let addr = hex::<6>("7ca89b233c2d");
        let a = ar(&key, &rand);
        let x: [u8; 16] = core::array::from_fn(|i| addr[i % 6].wrapping_add(a[i] ^ rand[i]));
        assert_eq!(x, hex("2e4b417b9a2a9cfd7d8417d9a6a556eb"));
    }

    #[test]
    #[rustfmt::skip] // one vector per line, as in Part G
    fn e1_matches_part_g() {
        for (rand, addr, key, sres, aco) in [
            ("00000000000000000000000000000000", "000000000000", "00000000000000000000000000000000", "056c0fe6", "48afcdd4bd40fef76693b113"),
            ("bc3f30689647c8d7c5a03ca80a91eceb", "7ca89b233c2d", "159dd9f43fc3d328efba0cd8a861fa57", "8d5205c5", "3ed75df4abd9af638d144e94"),
            ("0891caee063f5da1809577ff94ccdcfb", "c62f19f6ce98", "45298d06e46bac21421ddfbed94c032b", "00507e5f", "2a5f19fbf60907e69f39ca9f"),
            ("0ecd61782b4128480c05dc45542b1b8c", "f428f0e624b3", "35949a914225fabad91995d226de1d92", "80e5629c", "a6fe4dcde3924611d3cc6ba1"),
        ] {
            assert_eq!(e1(&hex(key), &hex(rand), &hex(addr)), (hex(sres), hex(aco)), "rand {rand}");
        }
    }

    #[test]
    #[rustfmt::skip] // one vector per line, as in Part G
    fn e21_matches_part_g() {
        for (rand, addr, ka) in [
            ("00000000000000000000000000000000", "000000000000", "d14ca028545ec262cee700e39b5c39ee"),
            ("2dd9a550343191304013b2d7e1189d09", "cac4364303b6", "e62f8bac609139b3999aedbc9d228042"),
            ("dab3cffe9d5739d1b7bf4a667ae5ee24", "02f8fd4cd661", "b0376d0a9b338c2e133c32b69cb816b3"),
            ("13ecad08ad63c37f8a54dc56e82f4dc1", "9846c5ead4d9", "5b61e83ad04d23e9d1c698851fa30447"),
        ] {
            assert_eq!(e21(&hex(rand), &hex(addr)), hex(ka), "rand {rand}");
        }
    }

    #[test]
    #[rustfmt::skip] // one vector per line, as in Part G
    fn e22_matches_part_g() {
        // §10.3 (16-octet PINs, no augmentation; the sample lists no address) and §10.4 (PIN
        // lengths 16 down to 1, augmented with the listed address).
        for (rand, pin, addr, ka) in [
            ("001de169248850245a5f7cc7f0d6d633", "d5a51083a04a1971f18649ea8b79311a", "000000000000", "539e4f2732e5ae2de1e0401f0813bd0d"),
            ("67ed56bfcf99825f0c6b349369da30ab", "7885b515e84b1f082cc499976f1725ce", "000000000000", "04435771e03a9daceb8bb1a493ee9bd8"),
            ("40a94509238664f244ff8e3d13b119d3", "1ce44839badde30396d03c4c36f23006", "000000000000", "9cde4b60f9b5861ed9df80858bac6f7f"),
            ("24b101fd56117d42c0545a4247357048", "fd397c7f5c1f937cdf82d8816cc377e2", "000000000000", "a5f2adf328e4e6a2b42f19c8b74ba884"),
            ("321964061ac49a436f9fb9824ac63f8b", "ad955d58b6b8857820ac1262d617a6", "0314c0642543", "c0ec1a5694e2b48d54297911e6c98b8f"),
            ("d4ae20c80094547d7051931b5cc2a8d6", "e1232e2c5f3b833b3309088a87b6", "fabecc58e609", "d7b39be13e3692c65b4a9e17a9c55e17"),
            ("272b73a2e40db52a6a61c6520549794a", "549f2694f353f5145772d8ae1e", "20487681eb9f", "9ac64309a37c25c3b4a584fc002a1618"),
            ("7edb65f01a2f45a2bc9b24fb3390667e", "2e5a42797958557b23447ca8", "04f0d2737f02", "d3af4c81e3f482f062999dee7882a73b"),
            ("26a92358294dce97b1d79ec32a67e81a", "05fbad03f52fa9324f7732", "b9ac071f9d70", "be87b44d079d45a08a71d15208c5cb50"),
            ("0edef05327eab5262430f21fc91ce682", "8210e47390f3f48c32b3", "7a3cdfe377d1", "bf0706d76ec3b11cce724b311bf71ff5"),
            ("86290e2892f278ff6c3fb917b020576a", "3dcdffcfd086802107", "791a6a2c5cc3", "cdb0cc68f6f6fbd70b46652de3ef3ffb"),
            ("3ab52a65bb3b24a08eb6cd284b4b9d4b", "d0fb9b6838d464d8", "25a868db91ab", "983218718ca9aa97892e312d86dd9516"),
            ("a6dc447ff08d4b366ff96e6cf207e179", "9c57e10b4766cc", "54ebd9328cb6", "9cd6650ead86323e87cafb1ff516d1e0"),
            ("3348470a7ea6cc6eb81b40472133262c", "fcad169d7295", "430d572f8842", "98f1543ab4d87bd5ef5296fb5e3d3a21"),
            ("0f5bb150b4371ae4e5785293d22b7b0c", "b10d068bca", "b44775199f29", "c55070b72bc982adb972ed05d1a74ddb"),
            ("148662a4baa73cfadb55489159e476e1", "fb20f177", "a683bd0b1896", "7ec864df2f1637c7e81f2319ae8f4671"),
            ("193a1b84376c88882c8d3b4ee93ba8d5", "a123b9", "4459a44610f6", "ac0daabf17732f632e34ef193658bf5d"),
            ("1453db4d057654e8eb62d7d62ec3608c", "3eaf", "411fbbb51d1e", "1674f9dc2063cc2b83d3ef8ba692ebef"),
            ("1313f7115a9db842fcedc4b10088b48d", "6d", "008aa9be62d5", "38ec0258134ec3f08461ae5c328968a1"),
        ] {
            assert_eq!(e22(&hex(rand), &hex_vec(pin), &hex(addr)), hex(ka), "rand {rand}");
        }
    }

    #[test]
    #[rustfmt::skip] // one vector per line, as in Part G
    fn e3_matches_part_g() {
        for (rand, aco, key, kenc) in [
            ("00000000000000000000000000000000", "48afcdd4bd40fef76693b113", "00000000000000000000000000000000", "cc802aecc7312285912e90af6a1e1154"),
            ("950e604e655ea3800fe3eb4a28918087", "68f4f472b5586ac5850f5f74", "34e86915d20c485090a6977931f96df5", "c1beafea6e747e304cf0bd7734b0a9e2"),
            ("6a8ebcf5e6e471505be68d5eb8a3200c", "658d791a9554b77c0b2f7b9f", "35cf77b333c294671d426fa79993a133", "a3032b4df1cceba8adc1a04427224299"),
            ("5ecd6d75db322c75b6afbd799cb18668", "63f701c7013238bbf88714ee", "b9f90c53206792b1826838b435b87d4d", "ea520cfc546b00eb7c3a6cea3ecb39ed"),
        ] {
            assert_eq!(e3(&hex(key), &hex(rand), &hex(aco)), hex(kenc), "rand {rand}");
        }
    }

    #[test]
    #[should_panic]
    fn e22_rejects_an_empty_pin() {
        e22(&[0; 16], &[], &[0; 6]);
    }
}
