//! Every instruction alone through the native JIT and through the interpreter, from random state,
//! on any host with a backend: `jit_parity.rs` runs whole random programs, but only on x86-64, and
//! the AArch64 backend's inline operations had no other check. (No zero-overhead loop is active:
//! that is where the AArch64 backend's block ends differ, docs/jit.md.)
use xtensa_lx7::block::run_block;
use xtensa_lx7::{decode, disasm, step, Core, Cpu, FlatRam, Op};

const BASE: u32 = 0x4037_0000;
const DATA: u32 = BASE + 0x8000;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u32 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 16) as u32 }
    fn below(&mut self, n: u32) -> u32 { self.next() % n }
}

fn state(c: &Cpu) -> impl PartialEq + std::fmt::Debug {
    ((c.pc, c.ar, c.ps, c.sar, c.br, c.windowbase, c.windowstart, c.lbeg, c.lend, c.lcount), (c.fr, c.fcr, c.fsr, c.qr, c.accx, c.qacc_h, c.qacc_l, c.ua_state, c.sar_byte),
     (c.epc, c.exccause, c.excvaddr, c.acclo, c.acchi, c.m, c.scompare1, c.threadptr, c.insn_count))
}

#[test]
fn compiled_instructions_do_what_the_interpreter_does() {
    if !xtensa_lx7::jit::AVAILABLE { return; }
    let mut rng = Rng(0x5eed_0008);
    let (mut one, mut jit) = (Cpu::new(0), Cpu::new(0));
    jit.set_jit(true);
    let mut fill = vec![0u8; 0x1_0000];
    for b in fill.iter_mut() { *b = rng.next() as u8; }
    let (mut a, mut b) = (FlatRam::new(BASE, fill.len()), FlatRam::new(BASE, fill.len()));
    let (mut runs, mut compiled) = (0, 0);
    while runs < 30_000 {
        let w = rng.next();
        let i = decode(BASE, w.to_le_bytes());
        // WAITI waits; SIMCALL and BREAK are the machine's
        if matches!(i.op, Op::Ill | Op::IllN | Op::Waiti | Op::Simcall | Op::Break | Op::BreakN) { continue; }
        fill[..4].copy_from_slice(&w.to_le_bytes());
        fill[i.len as usize..i.len as usize + 3].copy_from_slice(&[0x06, 0xff, 0xff]);           // j .
        for r in [&mut a, &mut b] { r.mem.copy_from_slice(&fill); r.touch_all(); }
        let regs: [u32; 64] = std::array::from_fn(|_| match rng.below(4) { 0 => rng.below(64), 1 => rng.next(), _ => DATA + rng.below(0x1000) });
        let words: [u32; 24] = std::array::from_fn(|_| rng.next());
        for c in [&mut one, &mut jit] {
            c.reset();
            c.pc = BASE; c.ar = regs; c.ps = 0x4_0000 | words[0] & 0x3_0f20; c.windowstart = 1; c.windowbase = 0;
            c.sar = words[1] & 63; c.br = words[2] & 0xffff; c.cpenable = 0xff; c.lcount = 0; c.lend = 0; c.vecbase = BASE + 0x400;
            c.fcr = words[3] & 3; c.fsr = words[4] & 0xf80;
            c.fr.copy_from_slice(&words[8..24]);
            for (k, q) in c.qr.iter_mut().enumerate() { *q = u128::from(words[k]) << 96 | u128::from(words[k + 8]) << 32 | u128::from(words[k + 1]); }
        }
        let want = step(&mut one, &mut a).err();
        let before = jit.blocks.jit_instructions;
        let (_, got) = run_block(&mut jit, &mut b, 1);
        compiled += jit.blocks.jit_instructions - before;
        assert_eq!(got, want, "{}", disasm::format(&i));
        assert!(state(&jit) == state(&one), "{}: {:?}\ninterpreter {:?}", disasm::format(&i), state(&jit), state(&one));
        assert!(a.mem == b.mem, "{}: memory", disasm::format(&i));
        runs += 1;
    }
    assert!(compiled > 10_000, "the JIT ran only {compiled} of them");
}
