//! Xesppie, the ESP32-P4's SIMD unit (`xespv2p1` before v3, `xespv2p2` on v3; the ESP32-S31's is
//! `xespv3p0`, binutils' `latest` table, with the same operands per name): eight 128-bit
//! QR registers, the 256-bit QACC_H/QACC_L and the 40-bit XACC accumulators, SAR, SAR_BYTE,
//! FFT_BIT_WIDTH, UA_STATE and CFG (ESP32-P4 TRM v1.0, chapter 4).
//!
//! Decoding and disassembly come from Espressif's own opcode tables (`pie_table.rs`, generated
//! from binutils by `piegen.py`); the disassembly matches `riscv32-esp-elf-objdump`. Execution
//! follows the TRM's "Operation" pseudocode of each instruction (§ 4.7.2), for the families
//! below; any other PIE instruction stops the machine with its name (`Trap::Unimplemented`).
//! Accesses are in the TRM's force-alignment mode (§ 4.4.3.1): the low address bits are cleared,
//! as CFG.mis_ld/mis_st are left at their reset value 0 by ESP-IDF.

use crate::bus::Bus;

/// Which PIE a core has.
#[derive(Clone, Copy, PartialEq, Eq, Debug, emu_snap::Snap)]
pub enum PieVersion { V2p1, V2p2, V3p0 }

#[derive(Clone, Copy)]
pub enum Arg {
    /// a QR register
    Q(fn(i32) -> i32),
    /// one of the 16 GPRs PIE reaches: the field with bit 3 set (x8..x15, x24..x31)
    X(fn(i32) -> i32),
    /// a GPR by its full 5-bit field
    R(fn(i32) -> i32),
    /// an FP register
    F(fn(i32) -> i32),
    Imm(fn(i32) -> i32),
    /// a rounding mode / saturation mode by name (v2p2)
    Rm(fn(i32) -> i32),
    Sat(fn(i32) -> i32),
}

pub struct PieOp { pub name: &'static str, pub match_: u32, pub mask: u32, pub args: &'static [Arg] }

#[path = "pie_table.rs"]
#[allow(clippy::unreadable_literal, clippy::all)]
mod table;

/// The opcode-table entry of `raw`, the first match in the assembler's order.
pub fn lookup(version: PieVersion, raw: u32) -> Option<&'static PieOp> {
    let t = match version { PieVersion::V2p1 => table::TABLE_2P1, PieVersion::V2p2 => table::TABLE_2P2, PieVersion::V3p0 => table::TABLE_3P0 };
    t.iter().find(|op| raw & op.mask == op.match_)
}

/// Whether `raw` is in one of the opcode spaces PIE uses: custom-0..3, the RV64-only OP-IMM-32
/// and OP-32, and the 48/64-bit-reserved majors (as found in the v2.6.0 images, both versions).
pub fn is_pie_space(raw: u32) -> bool { matches!(raw & 0x7f, 0x0b | 0x1b | 0x2b | 0x3b | 0x5b | 0x7b | 0x1f | 0x3f | 0x5f | 0x7f) }

const RM: [&str; 8] = ["rdn", "rup", "raz", "rtz", "rhaz", "rhtz", "rne", "dyn"];
const SAT: [&str; 2] = ["trunc", "sat"];

/// objdump's rendering: mnemonic, a tab, the operands separated by commas.
pub fn format(op: &PieOp, raw: u32) -> String {
    let x = raw as i32;
    let ops: Vec<String> = op.args.iter().map(|a| match *a {
        Arg::Q(f) => format!("q{}", f(x)),
        Arg::X(f) => crate::disasm::XREG[(f(x) | 8) as usize & 31].to_string(),
        Arg::R(f) => crate::disasm::XREG[f(x) as usize & 31].to_string(),
        Arg::F(f) => crate::disasm::FREG[f(x) as usize & 31].to_string(),
        Arg::Imm(f) => f(x).to_string(),
        Arg::Rm(f) => RM.get(f(x) as usize).map_or(f(x).to_string(), |s| s.to_string()),
        Arg::Sat(f) => SAT.get(f(x) as usize).map_or(f(x).to_string(), |s| s.to_string()),
    }).collect();
    if ops.is_empty() { op.name.to_string() } else { format!("{}\t{}", op.name, ops.join(",")) }
}

/// The unit's state.
#[derive(Clone, emu_snap::Snap)]
pub struct PieState {
    pub q: [[u8; 16]; 8],
    /// QACC_L then QACC_H: 512 bits as sixteen 32-bit (8-bit MACs) or eight 64-bit (16-bit MACs) lanes
    pub qacc: [u8; 64],
    /// 40 bits, sign-extended
    pub xacc: i64,
    pub sar: u32,
    pub sar_byte: u32,
    pub fft_bit_width: u32,
    pub ua_state: [u8; 16],
    pub cfg: u32,
}
impl Default for PieState {
    fn default() -> Self { PieState { q: [[0; 16]; 8], qacc: [0; 64], xacc: 0, sar: 0, sar_byte: 0, fft_bit_width: 0, ua_state: [0; 16], cfg: 0 } }
}

/// An operand as decoded.
#[derive(Clone, Copy, Debug)]
enum V { Q(usize), X(u8), I(i32) }

/// What execution needs of the CPU.
pub struct Regs<'a> { pub x: &'a mut [u32; 32], pub pie: &'a mut PieState }

pub enum Outcome { Done, Unimplemented, Fault(u32, bool) }

fn lane_i(q: &[u8; 16], w: usize, i: usize) -> i64 {
    match w { 1 => q[i] as i8 as i64, 2 => i16::from_le_bytes([q[2 * i], q[2 * i + 1]]) as i64, _ => i32::from_le_bytes(q[4 * i..4 * i + 4].try_into().unwrap()) as i64 }
}
fn lane_u(q: &[u8; 16], w: usize, i: usize) -> i64 {
    match w { 1 => q[i] as i64, 2 => u16::from_le_bytes([q[2 * i], q[2 * i + 1]]) as i64, _ => u32::from_le_bytes(q[4 * i..4 * i + 4].try_into().unwrap()) as i64 }
}
fn set_lane(q: &mut [u8; 16], w: usize, i: usize, v: i64) { q[w * i..w * i + w].copy_from_slice(&v.to_le_bytes()[..w]); }
fn sat(v: i64, w: usize, signed: bool) -> i64 {
    let bits = 8 * w as u32;
    let (lo, hi) = if signed { (-(1i64 << (bits - 1)), (1i64 << (bits - 1)) - 1) } else { (0, (1i64 << bits) - 1) };
    v.clamp(lo, hi)
}
fn qacc32(p: &PieState, i: usize) -> i64 { i32::from_le_bytes(p.qacc[4 * i..4 * i + 4].try_into().unwrap()) as i64 }
fn set_qacc32(p: &mut PieState, i: usize, v: i64) { p.qacc[4 * i..4 * i + 4].copy_from_slice(&(v as i32).to_le_bytes()); }
fn qacc64(p: &PieState, i: usize) -> i64 { i64::from_le_bytes(p.qacc[8 * i..8 * i + 8].try_into().unwrap()) }
fn set_qacc64(p: &mut PieState, i: usize, v: i64) { p.qacc[8 * i..8 * i + 8].copy_from_slice(&v.to_le_bytes()); }

/// Element width and signedness from a name part like `s8`, `u16`, `32`.
fn width_of(part: &str) -> Option<(usize, bool)> {
    let signed = !part.starts_with('u');
    let n: usize = part.trim_start_matches(['s', 'u']).parse().ok()?;
    matches!(n, 8 | 16 | 32).then_some((n / 8, signed))
}

/// Execute `op` (`raw`). The caller checks that the unit is enabled.
pub fn execute<B: Bus>(op: &PieOp, raw: u32, r: Regs, bus: &mut B) -> Outcome {
    let x = raw as i32;
    let v: Vec<V> = op.args.iter().map(|a| match *a {
        Arg::Q(f) => V::Q(f(x) as usize & 7),
        Arg::X(f) => V::X(((f(x) | 8) & 31) as u8),
        Arg::R(f) => V::X((f(x) & 31) as u8),
        Arg::F(f) => V::I(f(x)),
        Arg::Imm(f) | Arg::Rm(f) | Arg::Sat(f) => V::I(f(x)),
    }).collect();
    let q = |k: usize| match v.get(k) { Some(V::Q(n)) => *n, _ => 0 };
    let xr = |k: usize| match v.get(k) { Some(V::X(n)) => *n as usize, _ => 0 };
    let imm = |k: usize| match v.get(k) { Some(V::I(n)) => *n, _ => 0 };
    let Regs { x: xs, pie: p } = r;
    let get = |xs: &[u32; 32], n: usize| if n == 0 { 0 } else { xs[n] };
    let set = |xs: &mut [u32; 32], n: usize, val: u32| if n != 0 { xs[n] = val; };
    macro_rules! load { ($addr:expr, $n:expr) => {{
        let a: u32 = $addr; let mut out = [0u8; 16];
        for k in 0..$n { match bus.read8(a.wrapping_add(k as u32)) { Ok(b) => out[k] = b, Err(_) => return Outcome::Fault(a, false) } }
        out
    }}; }
    macro_rules! store { ($addr:expr, $data:expr, $n:expr) => {{
        let a: u32 = $addr;
        for k in 0..$n { if bus.write8(a.wrapping_add(k as u32), $data[k]).is_err() { return Outcome::Fault(a, true); } }
    }}; }
    let parts: Vec<&str> = op.name.split('.').collect();
    let name = op.name;

    // ---- 128/64-bit loads and stores with pointer update (§ 4.7.2 ESP.VLD.*, ESP.VST.*)
    match name {
        "esp.vld.128.ip" | "esp.vld.128.xp" | "esp.ld.128.usar.ip" | "esp.ld.128.usar.xp" | "esp.vst.128.ip" | "esp.vst.128.xp" => {
            let (qu, a) = (q(0), xr(1));
            let base = get(xs, a);
            if name.contains("vst") { let d = p.q[qu]; store!(base & !15, d, 16); } else { p.q[qu] = load!(base & !15, 16); }
            if name.contains("usar") { p.sar_byte = base & 15; }
            let step = if name.ends_with(".ip") { imm(2) as u32 } else { get(xs, xr(2)) };
            set(xs, a, base.wrapping_add(step));
            return Outcome::Done;
        }
        "esp.vld.l.64.ip" | "esp.vld.h.64.ip" | "esp.vld.l.64.xp" | "esp.vld.h.64.xp" | "esp.vst.l.64.ip" | "esp.vst.h.64.ip" | "esp.vst.l.64.xp" | "esp.vst.h.64.xp" => {
            let (qu, a) = (q(0), xr(1));
            let base = get(xs, a);
            let half = if parts[2] == "h" { 8 } else { 0 };
            if parts[1] == "vst" { let d = p.q[qu]; store!(base & !7, &d[half..half + 8], 8); }
            else { let d = load!(base & !7, 8); p.q[qu][half..half + 8].copy_from_slice(&d[..8]); }
            let step = if name.ends_with(".ip") { imm(2) as u32 } else { get(xs, xr(2)) };
            set(xs, a, base.wrapping_add(step));
            return Outcome::Done;
        }
        "esp.vldbc.8.ip" | "esp.vldbc.16.ip" | "esp.vldbc.32.ip" | "esp.vldbc.8.xp" | "esp.vldbc.16.xp" | "esp.vldbc.32.xp" => {
            let w: usize = parts[2].parse::<usize>().unwrap() / 8;
            let (qu, a) = (q(0), xr(1));
            let base = get(xs, a);
            let d = load!(base & !(w as u32 - 1), w);
            for k in 0..16 / w { p.q[qu][w * k..w * k + w].copy_from_slice(&d[..w]); }
            let step = if name.ends_with(".ip") { imm(2) as u32 } else { get(xs, xr(2)) };
            set(xs, a, base.wrapping_add(step));
            return Outcome::Done;
        }
        "esp.ld.qacc.l.l.128.ip" | "esp.ld.qacc.l.h.128.ip" | "esp.ld.qacc.h.l.128.ip" | "esp.ld.qacc.h.h.128.ip"
        | "esp.st.qacc.l.l.128.ip" | "esp.st.qacc.l.h.128.ip" | "esp.st.qacc.h.l.128.ip" | "esp.st.qacc.h.h.128.ip" => {
            let a = xr(0);
            let base = get(xs, a);
            let off = if parts[2] == "h" { 32 } else { 0 } + if parts[3] == "h" { 16 } else { 0 };
            if parts[1] == "st" { let d = p.qacc; store!(base & !15, &d[off..off + 16], 16); }
            else { let d = load!(base & !15, 16); p.qacc[off..off + 16].copy_from_slice(&d); }
            set(xs, a, base.wrapping_add(imm(1) as u32));
            return Outcome::Done;
        }
        "esp.ld.ua.state.ip" | "esp.st.ua.state.ip" => {
            let a = xr(0);
            let base = get(xs, a);
            if parts[1] == "st" { let d = p.ua_state; store!(base & !15, d, 16); } else { p.ua_state = load!(base & !15, 16); }
            set(xs, a, base.wrapping_add(imm(1) as u32));
            return Outcome::Done;
        }
        "esp.ld.xacc.ip" => {
            let a = xr(0);
            let base = get(xs, a);
            let d = load!(base & !7, 8);
            p.xacc = (i64::from_le_bytes(d[..8].try_into().unwrap()) << 24) >> 24;
            set(xs, a, base.wrapping_add(imm(1) as u32));
            return Outcome::Done;
        }
        "esp.zero.q" => { p.q[q(0)] = [0; 16]; return Outcome::Done; }
        "esp.zero.qacc" => { p.qacc = [0; 64]; return Outcome::Done; }
        "esp.zero.xacc" => { p.xacc = 0; return Outcome::Done; }
        "esp.andq" | "esp.orq" | "esp.xorq" => {
            let (a, b) = (p.q[q(1)], p.q[q(2)]);
            for k in 0..16 { p.q[q(0)][k] = match parts[1] { "andq" => a[k] & b[k], "orq" => a[k] | b[k], _ => a[k] ^ b[k] }; }
            return Outcome::Done;
        }
        "esp.notq" => { let a = p.q[q(1)]; for k in 0..16 { p.q[q(0)][k] = !a[k]; } return Outcome::Done; }
        "esp.movx.w.sar" => { p.sar = get(xs, xr(0)) & 0x3f; return Outcome::Done; }
        "esp.movx.w.sar.bytes" => { p.sar_byte = get(xs, xr(0)) & 0xf; return Outcome::Done; }
        "esp.movx.w.cfg" => { p.cfg = get(xs, xr(0)); return Outcome::Done; }
        "esp.movx.w.fft.bit.width" => { p.fft_bit_width = get(xs, xr(0)) & 0xf; return Outcome::Done; }
        "esp.movx.w.xacc.l" => { p.xacc = (p.xacc & !0xffff_ffff) | get(xs, xr(0)) as i64; p.xacc = (p.xacc << 24) >> 24; return Outcome::Done; }
        "esp.movx.w.xacc.h" => { p.xacc = (p.xacc & 0xffff_ffff) | ((get(xs, xr(0)) as i64 & 0xff) << 32); p.xacc = (p.xacc << 24) >> 24; return Outcome::Done; }
        "esp.movx.r.sar" => { set(xs, xr(0), p.sar); return Outcome::Done; }
        "esp.movx.r.sar.bytes" => { set(xs, xr(0), p.sar_byte); return Outcome::Done; }
        "esp.movx.r.cfg" => { set(xs, xr(0), p.cfg); return Outcome::Done; }
        "esp.movx.r.fft.bit.width" => { set(xs, xr(0), p.fft_bit_width); return Outcome::Done; }
        "esp.movx.r.xacc.l" => { set(xs, xr(0), p.xacc as u32); return Outcome::Done; }
        "esp.movx.r.xacc.h" => { set(xs, xr(0), ((p.xacc >> 32) as i8) as i32 as u32); return Outcome::Done; }
        "esp.movi.8.a" | "esp.movi.16.a" | "esp.movi.32.a" => {
            let w = parts[2].parse::<usize>().unwrap() / 8;
            let val = lane_u(&p.q[q(0)], w, imm(2) as usize % (16 / w));
            set(xs, xr(1), val as u32);
            return Outcome::Done;
        }
        "esp.movi.8.q" | "esp.movi.16.q" | "esp.movi.32.q" => {
            let w = parts[2].parse::<usize>().unwrap() / 8;
            let val = get(xs, xr(1)) as i64;
            set_lane(&mut p.q[q(0)], w, imm(2) as usize % (16 / w), val);
            return Outcome::Done;
        }
        // {qy, qw} >> 8 × SAR_BYTE (ESP.SRC.Q); .QUP also moves qy into qw
        "esp.src.q" | "esp.src.q.qup" => {
            let (z, w, y) = (q(0), q(1), q(2));
            let mut cat = [0u8; 32];
            cat[..16].copy_from_slice(&p.q[w]); cat[16..].copy_from_slice(&p.q[y]);
            let s = p.sar_byte as usize & 15;
            let mut out = [0u8; 16]; out.copy_from_slice(&cat[s..s + 16]);
            p.q[z] = out;
            if name.ends_with("qup") { p.q[w] = p.q[y]; }
            return Outcome::Done;
        }
        "esp.src.q.ld.ip" | "esp.src.q.ld.xp" => {
            let (qu, a, w, y) = (q(0), xr(1), q(3), q(4));
            let base = get(xs, a);
            let mut cat = [0u8; 32];
            cat[..16].copy_from_slice(&p.q[w]); cat[16..].copy_from_slice(&p.q[y]);
            let s = p.sar_byte as usize & 15;
            p.q[w].copy_from_slice(&cat[s..s + 16]);
            p.q[qu] = load!(base & !15, 16);
            let step = if name.ends_with(".ip") { imm(2) as u32 } else { get(xs, xr(2)) };
            set(xs, a, base.wrapping_add(step));
            return Outcome::Done;
        }
        _ => {}
    }

    // ---- element-wise families
    // ESP.VSMULAS.{S8,U8,S16,U16}.QACC[.LD.INCP]: QACC lanes += qx[i] × qy[sel], saturated to
    // the lane (32 bits for 8-bit data, 64 bits for 16-bit data, § 4.7.2)
    if parts.len() >= 4 && parts[1] == "vsmulas" && parts[3] == "qacc" {
        let Some((w, signed)) = width_of(parts[2]) else { return Outcome::Unimplemented };
        let ld = name.ends_with("ld.incp");
        let (qx, qy, sel) = if ld { (q(2), q(3), imm(4)) } else { (q(0), q(1), imm(2)) };
        let lanes = 16 / w;
        let elem = |q: &[u8; 16], i| if signed { lane_i(q, w, i) } else { lane_u(q, w, i) };
        let t = elem(&p.q[qy], sel as usize % lanes);
        for i in 0..lanes {
            let prod = elem(&p.q[qx], i) * t;
            if w == 1 { let a = qacc32(p, i) + prod; set_qacc32(p, i, a.clamp(i32::MIN as i64, i32::MAX as i64)); }
            else { let a = qacc64(p, i).saturating_add(prod); set_qacc64(p, i, a); }
        }
        if ld { let a = xr(1); let base = get(xs, a); p.q[q(0)] = load!(base & !15, 16); set(xs, a, base.wrapping_add(16)); }
        return Outcome::Done;
    }
    // ESP.VMULAS.{S8,U8,S16,U16}.{QACC,XACC}[.LD/.ST.IP/.XP]: lanes += qx[i] × qy[i] (QACC), or XACC += Σ
    if parts.len() >= 4 && parts[1] == "vmulas" && (parts[3] == "qacc" || parts[3] == "xacc") {
        let Some((w, signed)) = width_of(parts[2]) else { return Outcome::Unimplemented };
        let mem = parts.len() > 4;
        if parts.get(4) == Some(&"ldbc") { return Outcome::Unimplemented; }
        let (qx, qy) = if mem { (q(3), q(4)) } else { (q(0), q(1)) };
        let lanes = 16 / w;
        let elem = |q: &[u8; 16], i| if signed { lane_i(q, w, i) } else { lane_u(q, w, i) };
        if parts[3] == "qacc" {
            for i in 0..lanes {
                let prod = elem(&p.q[qx], i) * elem(&p.q[qy], i);
                if w == 1 { let a = qacc32(p, i) + prod; set_qacc32(p, i, a.clamp(i32::MIN as i64, i32::MAX as i64)); }
                else { let a = qacc64(p, i).saturating_add(prod); set_qacc64(p, i, a); }
            }
        } else {
            let sum: i64 = (0..lanes).map(|i| elem(&p.q[qx], i) * elem(&p.q[qy], i)).sum();
            p.xacc = ((p.xacc + sum).clamp(-(1i64 << 39), (1i64 << 39) - 1) << 24) >> 24;
        }
        if mem {
            let (qu, a) = (q(0), xr(1));
            let base = get(xs, a);
            if parts[4] == "st" { let d = p.q[qu]; store!(base & !15, d, 16); } else { p.q[qu] = load!(base & !15, 16); }
            let step = if name.ends_with(".ip") { imm(2) as u32 } else { get(xs, xr(2)) };
            set(xs, a, base.wrapping_add(step));
        }
        return Outcome::Done;
    }
    // ESP.SRCMB.{S8,U8,S16,U16}.QACC qu, rs1: QACC lanes >>= rs1, saturated into qu's lanes
    if parts.len() == 4 && parts[1] == "srcmb" && parts[3] == "qacc" {
        let Some((w, signed)) = width_of(parts[2]) else { return Outcome::Unimplemented };
        let sh = get(xs, xr(1)) & 0x3f;
        let lanes = 16 / w;
        let mut out = [0u8; 16];
        for i in 0..lanes {
            let v = if w == 1 { qacc32(p, i) >> sh.min(31) } else { qacc64(p, i) >> sh.min(63) };
            if w == 1 { set_qacc32(p, i, v); } else { set_qacc64(p, i, v); }
            set_lane(&mut out, w, i, sat(v, w, signed));
        }
        p.q[q(0)] = out;
        return Outcome::Done;
    }
    // ESP.V{ADD,SUB}.*[.LD.INCP/.ST.INCP]: saturating lane arithmetic (TRM § 4.7.2.92ff: "saturated")
    if parts.len() >= 3 && matches!(parts[1], "vadd" | "vsub" | "vmax" | "vmin") {
        let Some((w, signed)) = width_of(parts[2]) else { return Outcome::Unimplemented };
        let mem = parts.len() > 3;
        let (qv, qx, qy) = if mem { (q(2), q(3), q(4)) } else { (q(0), q(1), q(2)) };
        let (a, b) = (p.q[qx], p.q[qy]);
        let elem = |q: &[u8; 16], i| if signed { lane_i(q, w, i) } else { lane_u(q, w, i) };
        let mut out = [0u8; 16];
        for i in 0..16 / w {
            let (u, v) = (elem(&a, i), elem(&b, i));
            let r = match parts[1] { "vadd" => sat(u + v, w, signed), "vsub" => sat(u - v, w, signed), "vmax" => u.max(v), _ => u.min(v) };
            set_lane(&mut out, w, i, r);
        }
        if mem {
            let (qu, a) = (q(0), xr(1));
            let base = get(xs, a);
            if parts[3] == "st" { let d = p.q[qu]; store!(base & !15, d, 16); } else { p.q[qu] = load!(base & !15, 16); }
            set(xs, a, base.wrapping_add(16));
        }
        p.q[qv] = out;
        return Outcome::Done;
    }
    // ESP.VSAT.* qz, qx, rs1, rs2: clamp lanes between rs1 and rs2
    if parts.len() == 3 && parts[1] == "vsat" {
        let Some((w, signed)) = width_of(parts[2]) else { return Outcome::Unimplemented };
        let ext = |v: u32| if signed { ((v as i64) << (64 - 8 * w)) >> (64 - 8 * w) } else { v as i64 & ((1i64 << (8 * w)) - 1) };
        let (r1, r2) = (ext(get(xs, xr(2))), ext(get(xs, xr(3))));
        let (lo, hi) = (r1.min(r2), r1.max(r2));
        let a = p.q[q(1)];
        let mut out = [0u8; 16];
        for i in 0..16 / w { let e = if signed { lane_i(&a, w, i) } else { lane_u(&a, w, i) }; set_lane(&mut out, w, i, e.clamp(lo, hi)); }
        p.q[q(0)] = out;
        return Outcome::Done;
    }
    // ESP.VZIP / VUNZIP .8/.16/.32 qx, qy: interleave / de-interleave the 32 bytes of {qy, qx}
    if parts.len() == 3 && (parts[1] == "vzip" || parts[1] == "vunzip") {
        let w: usize = parts[2].parse::<usize>().unwrap_or(8) / 8;
        let (qx, qy) = (q(0), q(1));
        let src = [p.q[qx], p.q[qy]];
        let n = 16 / w;
        let el = |k: usize| { let (r, i) = (k / n, k % n); src[r][w * i..w * i + w].to_vec() };
        let mut out = [0u8; 32];
        for k in 0..2 * n {
            let from = if parts[1] == "vzip" { if k % 2 == 0 { k / 2 } else { n + k / 2 } } else if k < n { 2 * k } else { 2 * (k - n) + 1 };
            out[w * k..w * k + w].copy_from_slice(&el(from));
        }
        p.q[qx].copy_from_slice(&out[..16]); p.q[qy].copy_from_slice(&out[16..]);
        return Outcome::Done;
    }
    // ESP.VEXT.{S8,U8,S16,U16} qz, qv, qw: widen qw's lanes, low half into qz, high half into qv
    if parts.len() == 3 && parts[1] == "vext" {
        let Some((w, signed)) = width_of(parts[2]) else { return Outcome::Unimplemented };
        let a = p.q[q(2)];
        let n = 16 / w;
        let mut lo = [0u8; 16]; let mut hi = [0u8; 16];
        for i in 0..n { let e = if signed { lane_i(&a, w, i) } else { lane_u(&a, w, i) }; if i < n / 2 { set_lane(&mut lo, 2 * w, i, e) } else { set_lane(&mut hi, 2 * w, i - n / 2, e) } }
        p.q[q(0)] = lo; p.q[q(1)] = hi;
        return Outcome::Done;
    }
    Outcome::Unimplemented
}
