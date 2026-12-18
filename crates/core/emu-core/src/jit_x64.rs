//! A small x86-64 encoder: only what the block compilers emit. Written from the Intel SDM,
//! volume 2; every form is checked byte for byte against GNU `as` in the tests below (the
//! fixture keeps that check running where no assembler is installed).
#![allow(dead_code)]

/// A general-purpose register by its hardware number.
pub type Reg = u8;
pub const RAX: Reg = 0; pub const RCX: Reg = 1; pub const RDX: Reg = 2; pub const RBX: Reg = 3;
pub const RSP: Reg = 4; pub const RBP: Reg = 5; pub const RSI: Reg = 6; pub const RDI: Reg = 7;
pub const R8: Reg = 8; pub const R9: Reg = 9; pub const R10: Reg = 10; pub const R11: Reg = 11;
pub const R12: Reg = 12; pub const R13: Reg = 13; pub const R14: Reg = 14; pub const R15: Reg = 15;

/// Condition codes (the low nibble of Jcc/SETcc/CMOVcc).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cond { O = 0, No = 1, B = 2, Ae = 3, E = 4, Ne = 5, Be = 6, A = 7, S = 8, Ns = 9, P = 10, Np = 11, L = 12, Ge = 13, Le = 14, G = 15 }

/// `[base + index * scale + disp]`; `index` is never RSP.
#[derive(Clone, Copy, Debug)]
pub struct Mem { pub base: Reg, pub index: Option<(Reg, u8)>, pub disp: i32 }
/// `[base + disp]`
pub fn mem(base: Reg, disp: i32) -> Mem { Mem { base, index: None, disp } }
/// `[base + index * scale + disp]`, scale 1, 2, 4 or 8
pub fn mem_idx(base: Reg, index: Reg, scale: u8, disp: i32) -> Mem { debug_assert!(index != RSP); Mem { base, index: Some((index, scale)), disp } }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Label(pub usize);

/// ALU operations sharing the 00..3F opcode row and the /digit of 81/83.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Alu { Add = 0, Or = 1, And = 4, Sub = 5, Xor = 6, Cmp = 7 }
/// Shift group 2: the /digit of C1/D3.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shift { Rol = 0, Ror = 1, Shl = 4, Shr = 5, Sar = 7 }

pub struct Asm {
    pub code: Vec<u8>,
    labels: Vec<Option<usize>>,
    /// (offset of the rel32 field, label): the field is relative to the byte after it
    fixups: Vec<(usize, usize)>,
}

#[allow(clippy::new_without_default, reason = "assembler construction reserves its expected code capacity")]
impl Asm {
    pub fn new() -> Self { Asm { code: Vec::with_capacity(1024), labels: Vec::new(), fixups: Vec::new() } }
    #[allow(clippy::len_without_is_empty, reason = "the length is exposed as a code offset, not as a collection API")]
    pub fn len(&self) -> usize { self.code.len() }
    pub fn here(&self) -> usize { self.code.len() }
    pub fn label(&mut self) -> Label { self.labels.push(None); Label(self.labels.len() - 1) }
    pub fn bind(&mut self, l: Label) { debug_assert!(self.labels[l.0].is_none()); self.labels[l.0] = Some(self.code.len()); }
    pub fn is_bound(&self, l: Label) -> bool { self.labels[l.0].is_some() }
    /// Resolve every jump to its label; every label used must be bound.
    pub fn finish(mut self) -> Vec<u8> {
        for (at, l) in std::mem::take(&mut self.fixups) {
            let target = self.labels[l].expect("unbound label");
            let rel = target as i64 - (at as i64 + 4);
            self.code[at..at + 4].copy_from_slice(&(rel as i32).to_le_bytes());
        }
        self.code
    }

    fn b(&mut self, v: u8) { self.code.push(v); }
    fn d(&mut self, v: u32) { self.code.extend_from_slice(&v.to_le_bytes()); }
    fn rel32(&mut self, l: Label) { self.fixups.push((self.code.len(), l.0)); self.d(0); }
    /// REX prefix when any bit is needed (or `force`, for the byte registers SPL..DIL).
    fn rex(&mut self, w: bool, r: Reg, x: Reg, b: Reg, force: bool) {
        let v = 0x40 | (w as u8) << 3 | ((r >> 3) & 1) << 2 | ((x >> 3) & 1) << 1 | ((b >> 3) & 1);
        if v != 0x40 || force { self.b(v); }
    }
    /// ModRM (+SIB, +displacement) for a memory operand.
    fn modrm_mem(&mut self, reg: u8, m: Mem) {
        let reg = (reg & 7) << 3;
        let base = m.base & 7;
        // RBP/R13 as a base have no displacement-free form
        let (md, disp8) = if m.disp == 0 && base != 5 { (0u8, false) } else if (-128..128).contains(&m.disp) { (1, true) } else { (2, false) };
        match m.index {
            None if base == 4 => { self.b(md << 6 | reg | 4); self.b(0x24); }
            None => self.b(md << 6 | reg | base),
            Some((ix, sc)) => {
                let ss = match sc { 1 => 0, 2 => 1, 4 => 2, 8 => 3, _ => panic!("scale") };
                self.b(md << 6 | reg | 4);
                self.b(ss << 6 | (ix & 7) << 3 | base);
            }
        }
        match md { 1 if disp8 => self.b(m.disp as i8 as u8), 2 => self.d(m.disp as u32), _ => {} }
    }
    fn op_mem(&mut self, w: bool, opcode: &[u8], reg: u8, m: Mem) {
        let x = m.index.map_or(0, |(i, _)| i);
        self.rex(w, reg, x, m.base, false);
        for &o in opcode { self.b(o); }
        self.modrm_mem(reg, m);
    }
    fn op_rr(&mut self, w: bool, opcode: &[u8], reg: u8, rm: Reg) {
        self.rex(w, reg, 0, rm, false);
        for &o in opcode { self.b(o); }
        self.b(0xc0 | (reg & 7) << 3 | (rm & 7));
    }

    // ---------------------------------------------------------------- moves
    /// `mov r32, r32` (zero-extends into the 64-bit register)
    pub fn mov(&mut self, dst: Reg, src: Reg) { self.op_rr(false, &[0x89], src, dst); }
    pub fn mov_x(&mut self, dst: Reg, src: Reg) { self.op_rr(true, &[0x89], src, dst); }
    /// `mov r32, imm32`
    pub fn mov_imm(&mut self, dst: Reg, imm: u32) {
        self.rex(false, 0, 0, dst, false); self.b(0xb8 + (dst & 7)); self.d(imm);
    }
    /// `mov r64, imm64`, or the zero-extending 32-bit form when it fits
    pub fn mov_imm64(&mut self, dst: Reg, imm: u64) {
        if imm <= u32::MAX as u64 { self.mov_imm(dst, imm as u32); return; }
        self.rex(true, 0, 0, dst, false); self.b(0xb8 + (dst & 7)); self.code.extend_from_slice(&imm.to_le_bytes());
    }
    pub fn load(&mut self, dst: Reg, m: Mem) { self.op_mem(false, &[0x8b], dst, m); }
    pub fn load_x(&mut self, dst: Reg, m: Mem) { self.op_mem(true, &[0x8b], dst, m); }
    pub fn store(&mut self, m: Mem, src: Reg) { self.op_mem(false, &[0x89], src, m); }
    pub fn store_x(&mut self, m: Mem, src: Reg) { self.op_mem(true, &[0x89], src, m); }
    /// `mov byte [m], r8`
    pub fn store8(&mut self, m: Mem, src: Reg) {
        let x = m.index.map_or(0, |(i, _)| i);
        self.rex(false, src, x, m.base, (4..8).contains(&src)); self.b(0x88); self.modrm_mem(src, m);
    }
    /// `mov word [m], r16`
    pub fn store16(&mut self, m: Mem, src: Reg) { self.b(0x66); self.op_mem(false, &[0x89], src, m); }
    /// `mov dword [m], imm32`
    pub fn store_imm(&mut self, m: Mem, imm: u32) { self.op_mem(false, &[0xc7], 0, m); self.d(imm); }
    pub fn load8u(&mut self, dst: Reg, m: Mem) { self.op_mem(false, &[0x0f, 0xb6], dst, m); }
    pub fn load16u(&mut self, dst: Reg, m: Mem) { self.op_mem(false, &[0x0f, 0xb7], dst, m); }
    pub fn load16s(&mut self, dst: Reg, m: Mem) { self.op_mem(false, &[0x0f, 0xbf], dst, m); }
    /// `movzx r32, r16` / `movsx r32, r16`
    pub fn zext16(&mut self, dst: Reg, src: Reg) { self.op_rr(false, &[0x0f, 0xb7], dst, src); }
    pub fn sext16(&mut self, dst: Reg, src: Reg) { self.op_rr(false, &[0x0f, 0xbf], dst, src); }
    /// `movzx r32, r8` (AL..BL only, so no REX question arises)
    pub fn zext8(&mut self, dst: Reg, src: Reg) { debug_assert!(src < 4); self.op_rr(false, &[0x0f, 0xb6], dst, src); }
    pub fn lea(&mut self, dst: Reg, m: Mem) { self.op_mem(false, &[0x8d], dst, m); }
    pub fn lea_x(&mut self, dst: Reg, m: Mem) { self.op_mem(true, &[0x8d], dst, m); }
    /// `lea r64, [rip + label]`
    pub fn lea_rip(&mut self, dst: Reg, l: Label) {
        self.rex(true, dst, 0, 0, false); self.b(0x8d); self.b((dst & 7) << 3 | 5); self.rel32(l);
    }

    // ---------------------------------------------------------------- arithmetic
    pub fn alu(&mut self, op: Alu, dst: Reg, src: Reg) { self.op_rr(false, &[(op as u8) << 3 | 1], src, dst); }
    pub fn alu_x(&mut self, op: Alu, dst: Reg, src: Reg) { self.op_rr(true, &[(op as u8) << 3 | 1], src, dst); }
    pub fn alu_imm(&mut self, op: Alu, dst: Reg, imm: i32) {
        if (-128..128).contains(&imm) { self.op_rr(false, &[0x83], op as u8, dst); self.b(imm as u8); }
        else if dst == RAX { self.b((op as u8) << 3 | 5); self.d(imm as u32); }
        else { self.op_rr(false, &[0x81], op as u8, dst); self.d(imm as u32); }
    }
    pub fn alu_imm_x(&mut self, op: Alu, dst: Reg, imm: i32) {
        if (-128..128).contains(&imm) { self.op_rr(true, &[0x83], op as u8, dst); self.b(imm as u8); }
        else { self.op_rr(true, &[0x81], op as u8, dst); self.d(imm as u32); }
    }
    /// `op dword [m], imm`
    pub fn alu_mem_imm(&mut self, op: Alu, m: Mem, imm: i32) {
        if (-128..128).contains(&imm) { self.op_mem(false, &[0x83], op as u8, m); self.b(imm as u8); }
        else { self.op_mem(false, &[0x81], op as u8, m); self.d(imm as u32); }
    }
    /// `op qword [m], imm`
    pub fn alu_mem_imm_x(&mut self, op: Alu, m: Mem, imm: i32) {
        if (-128..128).contains(&imm) { self.op_mem(true, &[0x83], op as u8, m); self.b(imm as u8); }
        else { self.op_mem(true, &[0x81], op as u8, m); self.d(imm as u32); }
    }
    /// `op r32, dword [m]`
    pub fn alu_load(&mut self, op: Alu, dst: Reg, m: Mem) { self.op_mem(false, &[(op as u8) << 3 | 3], dst, m); }
    /// `op r64, qword [m]`
    pub fn alu_load_x(&mut self, op: Alu, dst: Reg, m: Mem) { self.op_mem(true, &[(op as u8) << 3 | 3], dst, m); }
    pub fn test(&mut self, a: Reg, b: Reg) { self.op_rr(false, &[0x85], b, a); }
    pub fn test_imm(&mut self, a: Reg, imm: u32) { if a == RAX { self.b(0xa9); } else { self.op_rr(false, &[0xf7], 0, a); } self.d(imm); }
    /// `test dword [m], imm32`
    pub fn test_mem_imm(&mut self, m: Mem, imm: u32) { self.op_mem(false, &[0xf7], 0, m); self.d(imm); }
    /// `cmp word [m], imm8`
    pub fn cmp16_mem_imm(&mut self, m: Mem, imm: i8) { self.b(0x66); self.op_mem(false, &[0x83], 7, m); self.b(imm as u8); }
    pub fn inc_mem(&mut self, m: Mem) { self.op_mem(false, &[0xff], 0, m); }
    pub fn dec_mem(&mut self, m: Mem) { self.op_mem(false, &[0xff], 1, m); }
    pub fn neg(&mut self, r: Reg) { self.op_rr(false, &[0xf7], 3, r); }
    pub fn not(&mut self, r: Reg) { self.op_rr(false, &[0xf7], 2, r); }
    /// `mul r32`: EDX:EAX = EAX * r, unsigned
    pub fn mul(&mut self, r: Reg) { self.op_rr(false, &[0xf7], 4, r); }
    /// `imul r32`: EDX:EAX = EAX * r, signed
    pub fn imul1(&mut self, r: Reg) { self.op_rr(false, &[0xf7], 5, r); }
    /// `imul dst, src` (low 32 bits)
    pub fn imul(&mut self, dst: Reg, src: Reg) { self.op_rr(false, &[0x0f, 0xaf], dst, src); }
    /// `imul dst, src, imm32` (low 32 bits)
    pub fn imul_imm(&mut self, dst: Reg, src: Reg, imm: i32) { self.op_rr(false, &[0x69], dst, src); self.d(imm as u32); }
    /// `imul dst64, src64` (low 64 bits)
    pub fn imul_x(&mut self, dst: Reg, src: Reg) { self.op_rr(true, &[0x0f, 0xaf], dst, src); }
    /// `movsxd dst64, src32`
    pub fn movsxd(&mut self, dst: Reg, src: Reg) { self.op_rr(true, &[0x63], dst, src); }
    /// `div r32`: EAX = EDX:EAX / r, EDX = remainder, unsigned
    pub fn div(&mut self, r: Reg) { self.op_rr(false, &[0xf7], 6, r); }
    /// `idiv r32`: signed
    pub fn idiv(&mut self, r: Reg) { self.op_rr(false, &[0xf7], 7, r); }
    /// `cdq`: EDX = the sign of EAX
    pub fn cdq(&mut self) { self.b(0x99); }
    /// `bswap r32`
    pub fn bswap(&mut self, r: Reg) { self.rex(false, 0, 0, r, false); self.b(0x0f); self.b(0xc8 + (r & 7)); }
    /// `bsf dst, src`: index of the lowest set bit; ZF when src is zero (dst then undefined)
    pub fn bsf(&mut self, dst: Reg, src: Reg) { self.op_rr(false, &[0x0f, 0xbc], dst, src); }
    /// `movsx r32, byte [m]`
    pub fn load8s(&mut self, dst: Reg, m: Mem) { self.op_mem(false, &[0x0f, 0xbe], dst, m); }
    /// `movsx r32, r8` (AL..BL only)
    pub fn sext8(&mut self, dst: Reg, src: Reg) { debug_assert!(src < 4); self.op_rr(false, &[0x0f, 0xbe], dst, src); }
    pub fn shift_imm(&mut self, op: Shift, r: Reg, n: u8) {
        if n == 1 { self.op_rr(false, &[0xd1], op as u8, r); } else { self.op_rr(false, &[0xc1], op as u8, r); self.b(n); }
    }
    pub fn shift_imm_x(&mut self, op: Shift, r: Reg, n: u8) { self.op_rr(true, &[0xc1], op as u8, r); self.b(n); }
    /// shift by CL (modulo 32)
    pub fn shift_cl(&mut self, op: Shift, r: Reg) { self.op_rr(false, &[0xd3], op as u8, r); }
    /// shift a 64-bit register by CL (modulo 64)
    pub fn shift_cl_x(&mut self, op: Shift, r: Reg) { self.op_rr(true, &[0xd3], op as u8, r); }
    /// `bsr dst, src`: index of the highest set bit; ZF when src is zero (dst then undefined)
    pub fn bsr(&mut self, dst: Reg, src: Reg) { self.op_rr(false, &[0x0f, 0xbd], dst, src); }
    /// `bt a, b`: CF = bit (b mod 32) of a
    pub fn bt(&mut self, a: Reg, b: Reg) { self.op_rr(false, &[0x0f, 0xa3], b, a); }
    /// `bt a64, b64`: CF = bit (b mod 64) of a
    pub fn bt_x(&mut self, a: Reg, b: Reg) { self.op_rr(true, &[0x0f, 0xa3], b, a); }
    pub fn bt_imm(&mut self, a: Reg, n: u8) { self.op_rr(false, &[0x0f, 0xba], 4, a); self.b(n); }
    /// `bt a64, n`
    pub fn bt_imm_x(&mut self, a: Reg, n: u8) { self.op_rr(true, &[0x0f, 0xba], 4, a); self.b(n); }
    pub fn cmov(&mut self, c: Cond, dst: Reg, src: Reg) { self.op_rr(false, &[0x0f, 0x40 | c as u8], dst, src); }
    /// `setcc r8` (AL..BL)
    pub fn setcc(&mut self, c: Cond, dst: Reg) { debug_assert!(dst < 4); self.op_rr(false, &[0x0f, 0x90 | c as u8], 0, dst); }

    // ---------------------------------------------------------------- scalar single precision (XMM0..XMM7)
    /// `movd xmm, r32`
    pub fn movd_to_xmm(&mut self, x: u8, r: Reg) { self.b(0x66); self.op_rr(false, &[0x0f, 0x6e], x, r); }
    /// `movd r32, xmm`
    pub fn movd_from_xmm(&mut self, r: Reg, x: u8) { self.b(0x66); self.op_rr(false, &[0x0f, 0x7e], x, r); }
    pub fn addss(&mut self, dst: u8, src: u8) { self.b(0xf3); self.op_rr(false, &[0x0f, 0x58], dst, src); }
    pub fn subss(&mut self, dst: u8, src: u8) { self.b(0xf3); self.op_rr(false, &[0x0f, 0x5c], dst, src); }
    pub fn mulss(&mut self, dst: u8, src: u8) { self.b(0xf3); self.op_rr(false, &[0x0f, 0x59], dst, src); }

    // ---------------------------------------------------------------- control
    pub fn jmp(&mut self, l: Label) { self.b(0xe9); self.rel32(l); }
    pub fn jcc(&mut self, c: Cond, l: Label) { self.b(0x0f); self.b(0x80 | c as u8); self.rel32(l); }
    pub fn jmp_reg(&mut self, r: Reg) { self.op_rr(false, &[0xff], 4, r); }
    pub fn call_reg(&mut self, r: Reg) { self.op_rr(false, &[0xff], 2, r); }
    /// `call qword [m]`
    pub fn call_mem(&mut self, m: Mem) { self.op_mem(false, &[0xff], 2, m); }
    pub fn ret(&mut self) { self.b(0xc3); }
    pub fn nop(&mut self) { self.b(0x90); }
    pub fn push(&mut self, r: Reg) { self.rex(false, 0, 0, r, false); self.b(0x50 + (r & 7)); }
    pub fn pop(&mut self, r: Reg) { self.rex(false, 0, 0, r, false); self.b(0x58 + (r & 7)); }
}

// ------------------------------------------------------------------ executable memory
extern "C" {
    fn mmap(addr: *mut std::ffi::c_void, len: usize, prot: std::ffi::c_int, flags: std::ffi::c_int, fd: std::ffi::c_int, off: i64) -> *mut std::ffi::c_void;
    fn munmap(addr: *mut std::ffi::c_void, len: usize) -> std::ffi::c_int;
}

/// Make the instruction stream of this CPU catch up with the stores to code memory: SERIALIZE
/// where the CPU has it, else IRET to the next instruction, which is core-serializing at any
/// privilege level and, unlike CPUID, never exits to a hypervisor. This is Linux's `sync_core`
/// (arch/x86/include/asm/sync_core.h); stores alone, even with MFENCE, are not enough.
///
/// Without it, generated code sometimes ran the bytes a block had before the code cache was
/// reset and the place was written again: under load on a KVM guest, about one run in twenty of
/// a firmware that restarts all the time (and every run when the cache is reset every 200
/// blocks, `M5EMU_JIT_FLUSH_EVERY`) died of SIGSEGV or SIGILL in generated code, at an
/// instruction pointer whose bytes could not have faulted that way.
pub fn sync_core() {
    use std::sync::atomic::{AtomicU8, Ordering};
    // 0 unknown, 1 SERIALIZE, 2 IRET
    static HOW: AtomicU8 = AtomicU8::new(0);
    let how = match HOW.load(Ordering::Relaxed) {
        0 => {
            // CPUID.(EAX=7, ECX=0):EDX[14] (Intel SDM vol. 2, CPUID; SERIALIZE)
            let leaves = std::arch::x86_64::__cpuid(0).eax;
            let serialize = leaves >= 7 && std::arch::x86_64::__cpuid_count(7, 0).edx & (1 << 14) != 0;
            let how = if serialize { 1 } else { 2 };
            HOW.store(how, Ordering::Relaxed);
            how
        }
        h => h,
    };
    if how == 1 {
        // SAFETY: SERIALIZE (0f 01 e8) exists on this CPU (checked above); it only waits.
        unsafe { std::arch::asm!(".byte 0x0f, 0x01, 0xe8", options(nostack, preserves_flags)) };
    } else {
        iret_to_self();
    }
}

/// IRET to the next instruction (Linux's `iret_to_self` for x86-64).
#[inline(never)]
fn iret_to_self() {
    // SAFETY: pushes an IRET frame for the current privilege level (SS, the stack pointer before
    // the pushes, RFLAGS, CS, the address after IRETQ), which returns to the next instruction
    // with the stack and flags as they were.
    unsafe {
        std::arch::asm!(
            "mov {t:e}, ss",
            "push {t}",
            "push rsp",
            "add qword ptr [rsp], 8",
            "pushfq",
            "mov {t:e}, cs",
            "push {t}",
            "lea {t}, [rip + 2f]",
            "push {t}",
            "iretq",
            "2:",
            t = out(reg) _,
        );
    }
}

/// Executable memory for compiled blocks, appended to until the owner resets it.
pub struct CodeCache { base: *mut u8, size: usize, used: usize }
// SAFETY: Moving the cache transfers ownership of its process-local mapping. Access to the
// mapping remains synchronized through the cache.
unsafe impl Send for CodeCache {}
// SAFETY: Shared access cannot mutate the mapping; code is written only through `&mut self`.
unsafe impl Sync for CodeCache {}

impl CodeCache {
    /// `size` bytes of address space, or `None` when the host refuses executable memory.
    pub fn new(size: usize) -> Option<CodeCache> {
        // SAFETY: A null address lets the kernel choose the mapping; the arguments borrow no
        // memory, and failure is checked before the pointer is stored. PROT_READ|WRITE|EXEC,
        // MAP_PRIVATE|MAP_ANONYMOUS|MAP_NORESERVE: pages are committed only as code is written.
        let p = unsafe { mmap(std::ptr::null_mut(), size, 7, 0x02 | 0x20 | 0x4000, -1, 0) };
        if p as isize == -1 || p.is_null() { return None; }
        Some(CodeCache { base: p as *mut u8, size, used: 0 })
    }
    pub fn remaining(&self) -> usize { self.size - self.used }
    pub fn used(&self) -> usize { self.used }
    pub fn reset(&mut self) { self.used = 0; }
    /// The host address of the cache's first byte (for profilers).
    pub fn base(&self) -> usize { self.base as usize }
    /// Append machine code; returns its byte offset in the cache.
    pub fn write(&mut self, bytes: &[u8]) -> Option<u32> {
        // keep entry points 16-byte aligned
        let off = (self.used + 15) & !15;
        if off + bytes.len() > self.size { return None; }
        // SAFETY: The bounds check keeps the destination inside the owned mapping, the source is
        // a distinct slice, and the exclusive borrow prevents concurrent writes.
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), self.base.add(off), bytes.len()); }
        self.used = off + bytes.len();
        // The bytes may replace code that ran here before a reset, and the thread may have moved
        // to another CPU since, or move before it jumps here: cross-modifying code, whose new
        // bytes only a core-serializing instruction makes sure the CPU runs (`sync_core`).
        sync_core();
        Some(off as u32)
    }
    /// Copy the executable address without retaining a reference to this cache.
    pub fn entry_point(&self, off: u32) -> *const u8 { self.base.wrapping_add(off as usize) }
}
impl Drop for CodeCache {
    fn drop(&mut self) {
        // SAFETY: the mapping is owned by this cache and no code from it can run any more: running
        // code borrows the cache's owner exclusively.
        unsafe { munmap(self.base as *mut std::ffi::c_void, self.size); }
    }
}

// ------------------------------------------------------------------ shared by the backends
/// Byte offsets of `TlbEntry` fields, for generated probes.
pub mod tlb_layout {
    use crate::bus::TlbEntry;
    pub const LO: i32 = std::mem::offset_of!(TlbEntry, lo) as i32;
    pub const HI: i32 = std::mem::offset_of!(TlbEntry, hi) as i32;
    pub const BASE: i32 = std::mem::offset_of!(TlbEntry, base) as i32;
    pub const VBASE: i32 = std::mem::offset_of!(TlbEntry, vbase) as i32;
    pub const WRITABLE: i32 = std::mem::offset_of!(TlbEntry, writable) as i32;
    pub const SRC: i32 = std::mem::offset_of!(TlbEntry, src) as i32;
    pub const OFF: i32 = std::mem::offset_of!(TlbEntry, off) as i32;
    /// log2 of the entry size
    pub const SHIFT: u8 = std::mem::size_of::<TlbEntry>().trailing_zeros() as u8;
    const _: () = assert!(std::mem::size_of::<TlbEntry>().is_power_of_two());
    const _: () = assert!(crate::bus::TLB_ENTRIES.is_power_of_two() && crate::bus::VPAGE_SHIFT <= 12);
}

/// Probe the software TLB at `tlb` for `size` bytes at ESI. On a hit RAX = the entry and R8 =
/// the offset of the access in it; otherwise it jumps to `slow`. A store (`write`) also needs a
/// writable mapping and a version bump that touches one page and not the first
/// `PREV_PAGE_BYTES` of it (an instruction may straddle into them), which `bump_version` then
/// does. Uses RCX; keeps ESI and EDX. The caller loads the host base (`tlb_layout::BASE`).
pub fn tlb_probe(a: &mut Asm, tlb: Reg, size: u32, write: bool, slow: Label) {
    use crate::bus::{PREV_PAGE_BYTES, TLB_ENTRIES, TLB_INDEX_SHIFT, TLB_XOR_SHIFT, VPAGE_SHIFT};
    a.mov(RAX, RSI); a.shift_imm(Shift::Shr, RAX, TLB_INDEX_SHIFT as u8);
    a.mov(RCX, RSI); a.shift_imm(Shift::Shr, RCX, TLB_XOR_SHIFT as u8);
    a.alu(Alu::Xor, RAX, RCX); a.alu_imm(Alu::And, RAX, TLB_ENTRIES as i32 - 1);
    a.shift_imm(Shift::Shl, RAX, tlb_layout::SHIFT); a.alu_x(Alu::Add, RAX, tlb);
    a.alu_load(Alu::Cmp, RSI, mem(RAX, tlb_layout::LO)); a.jcc(Cond::B, slow);
    a.load(R8, mem(RAX, tlb_layout::HI)); a.alu(Alu::Cmp, RSI, R8); a.jcc(Cond::Ae, slow);
    // subtract only after ordering the endpoints: addr + size could wrap at 4 GiB
    a.alu(Alu::Sub, R8, RSI); a.alu_imm(Alu::Cmp, R8, size as i32); a.jcc(Cond::B, slow);
    a.mov(R8, RSI); a.alu_load(Alu::Sub, R8, mem(RAX, tlb_layout::LO));
    if write {
        a.cmp16_mem_imm(mem(RAX, tlb_layout::WRITABLE), 0); a.jcc(Cond::E, slow);
        let page = (1u32 << VPAGE_SHIFT) - 1;
        a.mov(RCX, R8); a.alu_imm(Alu::And, RCX, page as i32); a.alu_imm(Alu::Sub, RCX, PREV_PAGE_BYTES as i32);
        a.alu_imm(Alu::Cmp, RCX, (page + 1 - PREV_PAGE_BYTES - size) as i32); a.jcc(Cond::A, slow);
    }
}

/// After a store through `tlb_probe`: move the version of the page written (RAX = the entry,
/// R8 = the offset, which this consumes; `pver` holds the version counters). Leaves the page's
/// version index in RCX.
pub fn bump_version(a: &mut Asm, pver: Reg) {
    a.load(RCX, mem(RAX, tlb_layout::VBASE)); a.shift_imm(Shift::Shr, R8, crate::bus::VPAGE_SHIFT as u8); a.alu(Alu::Add, RCX, R8);
    a.inc_mem(mem_idx(pver, RCX, 4, 0));
}

/// Block linking: find the block at the pc in EAX in the entry table (`emu_core::blocks`) whose
/// address is at `[ctx + entries]`, indexed by `hash`, and jump to its chain entry, the code
/// cache address at `[ctx + code]` plus its code offset, if it has code and may be entered from
/// another block; otherwise jump to `out`. Uses RCX and R8; keeps RAX and `ctx`.
pub fn chain_lookup(a: &mut Asm, ctx: Reg, entries: i32, code: i32, hash: crate::blocks::Hash, out: Label) {
    use crate::blocks::{layout, Hash, NONE, MUL};
    match hash {
        Hash::Xor(mask) => {
            a.mov(RCX, RAX); a.shift_imm(Shift::Shr, RCX, 1); a.mov(R8, RAX); a.shift_imm(Shift::Shr, R8, 16);
            a.alu(Alu::Xor, RCX, R8); a.alu_imm(Alu::And, RCX, mask as i32);
        }
        Hash::Mul(bits) => {
            a.mov(RCX, RAX); a.shift_imm(Shift::Shr, RCX, 1); a.imul_imm(RCX, RCX, MUL as i32); a.shift_imm(Shift::Shr, RCX, (32 - bits) as u8);
        }
    }
    a.shift_imm_x(Shift::Shl, RCX, layout::SHIFT); a.alu_load_x(Alu::Add, RCX, mem(ctx, entries));
    a.alu_load(Alu::Cmp, RAX, mem(RCX, layout::PC)); a.jcc(Cond::Ne, out);
    a.load8u(R8, mem(RCX, layout::CHAIN)); a.test(R8, R8); a.jcc(Cond::E, out);
    a.load(R8, mem(RCX, layout::CODE)); a.alu_imm(Alu::Cmp, R8, NONE as i32); a.jcc(Cond::E, out);
    a.alu_load_x(Alu::Add, R8, mem(ctx, code)); a.jmp_reg(R8);
}

/// The bus accesses of generated code, for any core: `extern "C"` functions over a concrete bus.
/// A load returns the value in bits 31..0, bit 32 a fault, bit 33 "the bus wants the block to
/// end" (`Bus::block_break`), bit 34 "the bus needs the machine before another block runs"
/// (`!Bus::chain_allowed`). A store returns bit 0 a fault, bits 1 and 2 as bits 33 and 34.
pub mod bus_helpers {
    use crate::bus::Bus;
    macro_rules! read_helper {
        ($name:ident, $f:ident) => {
            /// # Safety
            /// `bus` must be the exclusive pointer to a live bus of type `B` that generated code
            /// was given, for the duration of the call.
            pub unsafe extern "C" fn $name<B: Bus>(bus: *mut B, addr: u32, pc: u32) -> u64 {
                // SAFETY: generated code passes the exclusive bus pointer its caller supplied, and
                // the helper returns before generated code resumes.
                let bus = unsafe { &mut *bus };
                crate::prof!(H_READ);
                bus.note_pc(pc);
                match bus.$f(addr) { Ok(v) => v as u64 | (bus.block_break() as u64) << 33 | (!bus.chain_allowed() as u64) << 34, Err(_) => 1 << 32 }
            }
        };
    }
    read_helper!(h_read8, read8);
    read_helper!(h_read16, read16);
    read_helper!(h_read32, read32);
    macro_rules! write_helper {
        ($name:ident, $f:ident, $t:ty) => {
            /// # Safety
            /// As for the loads.
            pub unsafe extern "C" fn $name<B: Bus>(bus: *mut B, addr: u32, v: u32, pc: u32) -> u32 {
                // SAFETY: as for the loads.
                let bus = unsafe { &mut *bus };
                crate::prof!(H_WRITE);
                bus.note_pc(pc);
                match bus.$f(addr, v as $t) { Ok(()) => (bus.block_break() as u32) << 1 | (!bus.chain_allowed() as u32) << 2, Err(_) => 1 }
            }
        };
    }
    write_helper!(h_write8, write8, u8);
    write_helper!(h_write16, write16, u16);
    write_helper!(h_write32, write32, u32);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The reference program: assembler text (AT&T, one instruction per line) and our bytes
    /// for each line.
    fn program() -> Vec<(String, Vec<u8>)> {
        let mut out = Vec::new();
        macro_rules! t { ($txt:expr, |$a:ident| $e:expr) => {{ let mut $a = Asm::new(); $e; out.push(($txt.to_string(), $a.finish())); }} }
        let regs = [RAX, RCX, RDX, RBX, RSP, RBP, RSI, RDI, R8, R9, R10, R11, R12, R13, R14, R15];
        let n32 = ["eax", "ecx", "edx", "ebx", "esp", "ebp", "esi", "edi", "r8d", "r9d", "r10d", "r11d", "r12d", "r13d", "r14d", "r15d"];
        let n64 = ["rax", "rcx", "rdx", "rbx", "rsp", "rbp", "rsi", "rdi", "r8", "r9", "r10", "r11", "r12", "r13", "r14", "r15"];
        // every base register with small, large and no displacement, and with an index
        for (i, &b) in regs.iter().enumerate() {
            for disp in [0, 8, -4, 0x1234] {
                t!(format!("movl {}(%{}), %ecx", disp, n64[i]), |a| a.load(RCX, mem(b, disp)));
                t!(format!("movl %r9d, {}(%{})", disp, n64[i]), |a| a.store(mem(b, disp), R9));
            }
            if b != RSP {
                t!(format!("movl 0x120(%rbx,%{},4), %r10d", n64[i]), |a| a.load(R10, mem_idx(RBX, b, 4, 0x120)));
                t!(format!("movl (%{},%r11,1), %eax", n64[i]), |a| a.load(RAX, mem_idx(b, R11, 1, 0)));
            }
            t!(format!("movl %{}, %r13d", n32[i]), |a| a.mov(R13, b));
            t!(format!("movl %r12d, %{}", n32[i]), |a| a.mov(b, R12));
            t!(format!("movq %{}, %rbx", n64[i]), |a| a.mov_x(RBX, b));
            t!(format!("movl $0x89abcdef, %{}", n32[i]), |a| a.mov_imm(b, 0x89ab_cdef));
            t!(format!("movabsq $0x123456789a, %{}", n64[i]), |a| a.mov_imm64(b, 0x12_3456_789a));
            t!(format!("addl %{}, %esi", n32[i]), |a| a.alu(Alu::Add, RSI, b));
            t!(format!("subl $1, %{}", n32[i]), |a| a.alu_imm(Alu::Sub, b, 1));
            t!(format!("andl $0x3f, %{}", n32[i]), |a| a.alu_imm(Alu::And, b, 63));
            t!(format!("cmpl $0x12345, %{}", n32[i]), |a| a.alu_imm(Alu::Cmp, b, 0x12345));
            t!(format!("shrl $16, %{}", n32[i]), |a| a.shift_imm(Shift::Shr, b, 16));
            t!(format!("shll %cl, %{}", n32[i]), |a| a.shift_cl(Shift::Shl, b));
            t!(format!("pushq %{}", n64[i]), |a| a.push(b));
            t!(format!("popq %{}", n64[i]), |a| a.pop(b));
            t!(format!("leal 7(%r13,%{},8), %r11d", n64[i]), |a| if b != RSP { a.lea(R11, mem_idx(R13, b, 8, 7)) } else { a.lea(R11, mem(R13, 7)) });
        }
        // fix the one line the loop above cannot express with an index of RSP
        for (txt, _) in out.iter_mut() { if txt == "leal 7(%r13,%rsp,8), %r11d" { *txt = "leal 7(%r13), %r11d".into(); } }
        t!("movq 0x10(%rsp), %rax", |a| a.load_x(RAX, mem(RSP, 16)));
        t!("movq %r8, -8(%rbp)", |a| a.store_x(mem(RBP, -8), R8));
        t!("movb %sil, (%r9,%r8,1)", |a| a.store8(mem_idx(R9, R8, 1, 0), RSI));
        t!("movb %dl, 3(%rax)", |a| a.store8(mem(RAX, 3), RDX));
        t!("movw %dx, (%r9,%r8,1)", |a| a.store16(mem_idx(R9, R8, 1, 0), RDX));
        t!("movl $0x11223344, 0x40(%rbx)", |a| a.store_imm(mem(RBX, 0x40), 0x1122_3344));
        t!("movzbl (%r9,%r8,1), %ecx", |a| a.load8u(RCX, mem_idx(R9, R8, 1, 0)));
        t!("movzwl 2(%r9), %r10d", |a| a.load16u(R10, mem(R9, 2)));
        t!("movswl (%r9,%r8,1), %ecx", |a| a.load16s(RCX, mem_idx(R9, R8, 1, 0)));
        t!("movzwl %r9w, %ecx", |a| a.zext16(RCX, R9));
        t!("movswl %dx, %r10d", |a| a.sext16(R10, RDX));
        t!("movzbl %al, %eax", |a| a.zext8(RAX, RAX));
        t!("leaq 0x88(%rbx), %rsi", |a| a.lea_x(RSI, mem(RBX, 0x88)));
        t!("orq %rdx, %rax", |a| a.alu_x(Alu::Or, RAX, RDX));
        t!("xorl %r10d, %r11d", |a| a.alu(Alu::Xor, R11, R10));
        t!("addq $0x28, %rsp", |a| a.alu_imm_x(Alu::Add, RSP, 0x28));
        t!("subq $0x1000, %rsp", |a| a.alu_imm_x(Alu::Sub, RSP, 0x1000));
        t!("addl $2, 0x2c(%rbx)", |a| a.alu_mem_imm(Alu::Add, mem(RBX, 0x2c), 2));
        t!("cmpl $0, 0x200(%rbx)", |a| a.alu_mem_imm(Alu::Cmp, mem(RBX, 0x200), 0));
        t!("cmpl $0x400812a0, 0x10(%rbx)", |a| a.alu_mem_imm(Alu::Cmp, mem(RBX, 0x10), 0x4008_12a0));
        t!("subl 0x10(%rsp), %eax", |a| a.alu_load(Alu::Sub, RAX, mem(RSP, 16)));
        t!("testl %r10d, %r10d", |a| a.test(R10, R10));
        t!("testl $0x80000000, %ecx", |a| a.test_imm(RCX, 0x8000_0000));
        t!("testl $4, 0x90(%rbx)", |a| a.test_mem_imm(mem(RBX, 0x90), 4));
        t!("cmpw $0, 0x14(%rax)", |a| a.cmp16_mem_imm(mem(RAX, 0x14), 0));
        t!("incl (%r9,%rcx,4)", |a| a.inc_mem(mem_idx(R9, RCX, 4, 0)));
        t!("decl 0x30(%rbx)", |a| a.dec_mem(mem(RBX, 0x30)));
        t!("negl %r8d", |a| a.neg(R8));
        t!("notl %eax", |a| a.not(RAX));
        t!("mull %ecx", |a| a.mul(RCX));
        t!("imull %r9d", |a| a.imul1(R9));
        t!("imull %r10d, %ecx", |a| a.imul(RCX, R10));
        t!("sarl $31, %edx", |a| a.shift_imm(Shift::Sar, RDX, 31));
        t!("shll %r8d", |a| a.shift_imm(Shift::Shl, R8, 1));
        t!("shlq $32, %rax", |a| a.shift_imm_x(Shift::Shl, RAX, 32));
        t!("shrq %cl, %rax", |a| a.shift_cl_x(Shift::Shr, RAX));
        t!("sarl %cl, %r9d", |a| a.shift_cl(Shift::Sar, R9));
        t!("bsrl %ecx, %edx", |a| a.bsr(RDX, RCX));
        t!("bsfl %r9d, %eax", |a| a.bsf(RAX, R9));
        t!("bsfl %ecx, %r10d", |a| a.bsf(R10, RCX));
        t!("imulq %rcx, %rax", |a| a.imul_x(RAX, RCX));
        t!("imull $0x9e3779b1, %ecx, %ecx", |a| a.imul_imm(RCX, RCX, 0x9e37_79b1u32 as i32));
        t!("imull $0x12345, %r9d, %eax", |a| a.imul_imm(RAX, R9, 0x12345));
        t!("imulq %r9, %r8", |a| a.imul_x(R8, R9));
        t!("movslq %ecx, %rax", |a| a.movsxd(RAX, RCX));
        t!("movslq %r10d, %r9", |a| a.movsxd(R9, R10));
        t!("divl %ecx", |a| a.div(RCX));
        t!("idivl %r9d", |a| a.idiv(R9));
        t!("cltd", |a| a.cdq());
        t!("bswapl %eax", |a| a.bswap(RAX));
        t!("bswapl %r11d", |a| a.bswap(R11));
        t!("movsbl (%r9,%r8,1), %ecx", |a| a.load8s(RCX, mem_idx(R9, R8, 1, 0)));
        t!("movsbl %dl, %eax", |a| a.sext8(RAX, RDX));
        t!("roll $7, %ecx", |a| a.shift_imm(Shift::Rol, RCX, 7));
        t!("rorl $13, %r9d", |a| a.shift_imm(Shift::Ror, R9, 13));
        t!("roll %cl, %eax", |a| a.shift_cl(Shift::Rol, RAX));
        t!("rorl %cl, %r10d", |a| a.shift_cl(Shift::Ror, R10));
        t!("sete %al", |a| a.setcc(Cond::E, RAX));
        t!("btl %edx, %ecx", |a| a.bt(RCX, RDX));
        t!("btl %r9d, %r8d", |a| a.bt(R8, R9));
        t!("btl $13, %r11d", |a| a.bt_imm(R11, 13));
        t!("btq $32, %rax", |a| a.bt_imm_x(RAX, 32));
        t!("cmovll %ecx, %eax", |a| a.cmov(Cond::L, RAX, RCX));
        t!("cmovael %r11d, %r9d", |a| a.cmov(Cond::Ae, R9, R11));
        t!("cmovsl %ecx, %edx", |a| a.cmov(Cond::S, RDX, RCX));
        t!("setb %al", |a| a.setcc(Cond::B, RAX));
        t!("setl %cl", |a| a.setcc(Cond::L, RCX));
        t!("movd %r9d, %xmm1", |a| a.movd_to_xmm(1, R9));
        t!("movd %eax, %xmm0", |a| a.movd_to_xmm(0, RAX));
        t!("movd %xmm0, %r10d", |a| a.movd_from_xmm(R10, 0));
        t!("movd %xmm1, %ecx", |a| a.movd_from_xmm(RCX, 1));
        t!("addss %xmm1, %xmm0", |a| a.addss(0, 1));
        t!("subss %xmm1, %xmm0", |a| a.subss(0, 1));
        t!("mulss %xmm0, %xmm1", |a| a.mulss(1, 0));
        t!("jmpq *%rax", |a| a.jmp_reg(RAX));
        t!("callq *%r11", |a| a.call_reg(R11));
        t!("callq *0x30(%rsp)", |a| a.call_mem(mem(RSP, 0x30)));
        t!("retq", |a| a.ret());
        t!("nop", |a| a.nop());
        t!("addq $1, (%r10)", |a| a.alu_mem_imm_x(Alu::Add, mem(R10, 0), 1));
        t!("orl $0x80000000, 4(%r10,%r8,8)", |a| a.alu_mem_imm(Alu::Or, mem_idx(R10, R8, 8, 4), i32::MIN));
        t!("btq %rcx, %r8", |a| a.bt_x(R8, RCX));
        t!("btq %r9, %rax", |a| a.bt_x(RAX, R9));
        t!("addq 0x18(%rdx), %rcx", |a| a.alu_load_x(Alu::Add, RCX, mem(RDX, 0x18)));
        t!("addq 8(%r14), %r8", |a| a.alu_load_x(Alu::Add, R8, mem(R14, 8)));
        // jumps to a label bound right after them: rel32 = 0
        t!("{disp32} jmp .+5", |a| { let l = a.label(); a.jmp(l); a.bind(l); });
        t!("{disp32} jne .+6", |a| { let l = a.label(); a.jcc(Cond::Ne, l); a.bind(l); });
        t!("{disp32} jbe .+6", |a| { let l = a.label(); a.jcc(Cond::Be, l); a.bind(l); });
        t!("leaq 0(%rip), %r11", |a| { let l = a.label(); a.lea_rip(R11, l); a.bind(l); });
        out
    }

    fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{:02x}", x)).collect() }

    #[test]
    fn both_ways_of_serializing_return() {
        for _ in 0..1000 { iret_to_self(); sync_core(); }
    }

    /// What a block cache does all the time: reset the code cache and write different code where
    /// other code ran a moment ago, then run it at once. Every call must run the new bytes.
    #[test]
    fn code_written_over_code_that_ran_runs_its_new_bytes() {
        let mut cc = CodeCache::new(1 << 20).expect("executable memory");
        for i in 0..200_000u32 {
            if i % 64 == 0 { cc.reset(); }
            // three shapes, so that stale bytes would decode differently
            let mut a = Asm::new();
            match i % 3 {
                0 => a.mov_imm(RAX, i),
                1 => { a.alu(Alu::Xor, RAX, RAX); a.alu_imm(Alu::Add, RAX, i as i32); }
                _ => { a.nop(); a.mov_imm64(RAX, i as u64 | 1 << 40); }
            }
            a.ret();
            let off = cc.write(&a.finish()).expect("room");
            // SAFETY: the code just written is a complete function of the C ABI returning in RAX
            let f: extern "C" fn() -> u64 = unsafe { std::mem::transmute(cc.entry_point(off)) };
            assert_eq!(f() as u32, i, "iteration {i} ran stale code");
        }
    }

    #[test]
    fn encodings_match_fixture() {
        let prog = program();
        let want: Vec<&str> = include_str!("../tests/fixtures/x64_expected.hex").lines().filter(|l| !l.starts_with('#') && !l.is_empty()).collect();
        assert_eq!(want.len(), prog.len(), "instruction count differs from the fixture; regenerate it with GNU as");
        for (w, (txt, ours)) in want.iter().zip(&prog) { assert_eq!(*w, hex(ours), "{}", txt); }
    }

    /// Assemble the reference text with GNU `as`, compare instruction by instruction, and with
    /// UPDATE_FIXTURE=1 rewrite the fixture.
    #[test]
    #[ignore = "needs GNU as and objcopy; regenerates the fixture with UPDATE_FIXTURE=1"]
    fn external_encodings_match_gnu_as() {
        let prog = program();
        let dir = std::env::temp_dir().join(format!("x64enc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut fixture = String::from("# bytes of each line of emu-core/src/jit_x64.rs tests::program(), from GNU as\n");
        for (i, (txt, ours)) in prog.iter().enumerate() {
            let (s, o, b) = (dir.join(format!("{i}.s")), dir.join(format!("{i}.o")), dir.join(format!("{i}.bin")));
            std::fs::write(&s, format!("{}\n", txt)).unwrap();
            assert!(std::process::Command::new("as").arg("--64").arg("-o").arg(&o).arg(&s).status().unwrap().success(), "as: {}", txt);
            assert!(std::process::Command::new("objcopy").args(["-O", "binary", "-j", ".text"]).arg(&o).arg(&b).status().unwrap().success());
            let theirs = std::fs::read(&b).unwrap();
            assert_eq!(hex(&theirs), hex(ours), "line {}: {}", i, txt);
            fixture.push_str(&hex(&theirs)); fixture.push('\n');
        }
        if std::env::var("UPDATE_FIXTURE").is_ok() { std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/x64_expected.hex"), fixture).unwrap(); }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
