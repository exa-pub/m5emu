//! objdump-compatible formatting, for the differential decoder test.

use crate::decode::{Comp, Insn, Op};

pub const XREG: [&str; 32] = [
    "zero", "ra", "sp", "gp", "tp", "t0", "t1", "t2", "s0", "s1", "a0", "a1", "a2", "a3", "a4", "a5",
    "a6", "a7", "s2", "s3", "s4", "s5", "s6", "s7", "s8", "s9", "s10", "s11", "t3", "t4", "t5", "t6",
];

fn r(n: u8) -> &'static str { XREG[(n & 31) as usize] }

pub const FREG: [&str; 32] = [
    "ft0", "ft1", "ft2", "ft3", "ft4", "ft5", "ft6", "ft7", "fs0", "fs1", "fa0", "fa1", "fa2", "fa3", "fa4", "fa5",
    "fa6", "fa7", "fs2", "fs3", "fs4", "fs5", "fs6", "fs7", "fs8", "fs9", "fs10", "fs11", "ft8", "ft9", "ft10", "ft11",
];
fn f(n: u8) -> &'static str { FREG[(n & 31) as usize] }

/// A static rounding mode as objdump appends it; dynamic (7) is not printed.
fn rm(v: i32) -> &'static str { match v & 7 { 0 => ",rne", 1 => ",rtz", 2 => ",rdn", 3 => ",rup", 4 => ",rmm", 7 => "", _ => ",unknown" } }

/// The address of a hardware-loop instruction, recovered from its encoded offset and the
/// absolute address the decoder made of it.
fn pc_of(i: &Insn) -> u32 {
    let off = match i.op { Op::LpSetupi => (((i.raw >> 15) & 0x1f) << 1) | (((i.raw >> 8) & 0xf) << 6), _ => (i.raw >> 20) << 1 };
    (i.imm as u32).wrapping_sub(off)
}

/// Zcmp's register list: {ra}, {ra,s0}, {ra,s0-s1} ... {ra,s0-s11}.
fn rlist(v: u32) -> String {
    match v { 4 => "{ra}".into(), 5 => "{ra,s0}".into(), 15 => "{ra,s0-s11}".into(), n => format!("{{ra,s0-s{}}}", n - 5) }
}

/// GNU objdump prints a bare CSR name when it knows one, else the number in hex.
fn csr_name(n: u32) -> String {
    let s = match n {
        0x001 => "fflags", 0x002 => "frm", 0x003 => "fcsr", 0x017 => "jvt",
        0x000 => "ustatus", 0x004 => "uie", 0x005 => "utvec", 0x040 => "uscratch", 0x041 => "uepc", 0x042 => "ucause", 0x043 => "utval", 0x044 => "uip",
        0x302 => "medeleg", 0x303 => "mideleg", 0x306 => "mcounteren", 0x320 => "mcountinhibit",
        0x300 => "mstatus", 0x301 => "misa", 0x304 => "mie", 0x305 => "mtvec",
        0x340 => "mscratch", 0x341 => "mepc", 0x342 => "mcause", 0x343 => "mtval", 0x344 => "mip",
        0x7a0 => "tselect", 0x7a1 => "tdata1", 0x7a2 => "tdata2", 0x7a3 => "tdata3", 0x7a5 => "tcontrol",
        0xb00 => "mcycle", 0xb02 => "minstret", 0xb80 => "mcycleh", 0xb82 => "minstreth",
        0xc00 => "cycle", 0xc01 => "time", 0xc02 => "instret", 0xc80 => "cycleh", 0xc81 => "timeh", 0xc82 => "instreth",
        0xf11 => "mvendorid", 0xf12 => "marchid", 0xf13 => "mimpid", 0xf14 => "mhartid",
        0x3a0..=0x3af => return format!("pmpcfg{}", n - 0x3a0),
        0x3b0..=0x3ef => return format!("pmpaddr{}", n - 0x3b0),
        0xb03..=0xb1f => return format!("mhpmcounter{}", n - 0xb00),
        0xb83..=0xb9f => return format!("mhpmcounter{}h", n - 0xb80),
        0x323..=0x33f => return format!("mhpmevent{}", n - 0x320),
        0xc03..=0xc1f => return format!("hpmcounter{}", n - 0xc00),
        0xc83..=0xc9f => return format!("hpmcounter{}h", n - 0xc80),
        _ => return format!("{:#x}", n),
    };
    s.to_string()
}

/// objdump (and GNU as) print a compressed instruction as the 32-bit instruction it expands to,
/// so that is what `format` does; `format_compressed` gives the literal `c.*` form instead.
pub fn format(i: &Insn) -> String {
    use Op::*;
    // the HINTs of c.addi (no immediate) and the RV32 shifts by 0, as objdump names them
    if i.comp == Comp::Addi && i.imm == 0 { return format!("addi\t{},{},0", r(i.rd), r(i.rd)); }
    if matches!(i.comp, Comp::Slli | Comp::Srli | Comp::Srai) && i.imm == 0 {
        return format!("c.{}64\t{}", match i.comp { Comp::Slli => "slli", Comp::Srli => "srli", _ => "srai" }, r(i.rd));
    }
    // HINT encodings have no 32-bit alias to print, so objdump keeps them in their `c.*` form
    if matches!(i.comp, Comp::Li | Comp::Slli | Comp::Mv | Comp::Add | Comp::Lui) && i.rd == 0 { return format_compressed(i); }
    if i.comp == Comp::Nop && i.imm != 0 { return format_compressed(i); }
    let (rd, rs1, rs2) = (r(i.rd), r(i.rs1), r(i.rs2));
    let m = |s: &str| s.to_string();
    let fr = (f(i.rd), f(i.rs1), f(i.rs2), f(((i.imm >> 8) & 31) as u8));
    match i.op {
        Flw => format!("flw\t{},{}({})", fr.0, i.imm, rs1),
        Fsw => format!("fsw\t{},{}({})", fr.2, i.imm, rs1),
        FmaddS | FmsubS | FnmsubS | FnmaddS => {
            let n = match i.op { FmaddS => "fmadd.s", FmsubS => "fmsub.s", FnmsubS => "fnmsub.s", _ => "fnmadd.s" };
            format!("{}\t{},{},{},{}{}", n, fr.0, fr.1, fr.2, fr.3, rm(i.imm))
        }
        FaddS | FsubS | FmulS | FdivS => {
            let n = match i.op { FaddS => "fadd.s", FsubS => "fsub.s", FmulS => "fmul.s", _ => "fdiv.s" };
            format!("{}\t{},{},{}{}", n, fr.0, fr.1, fr.2, rm(i.imm))
        }
        FsqrtS => format!("fsqrt.s\t{},{}{}", fr.0, fr.1, rm(i.imm)),
        FsgnjS | FsgnjnS | FsgnjxS if i.rs1 == i.rs2 => format!("{}\t{},{}", match i.op { FsgnjS => "fmv.s", FsgnjnS => "fneg.s", _ => "fabs.s" }, fr.0, fr.1),
        FsgnjS | FsgnjnS | FsgnjxS => format!("{}\t{},{},{}", match i.op { FsgnjS => "fsgnj.s", FsgnjnS => "fsgnjn.s", _ => "fsgnjx.s" }, fr.0, fr.1, fr.2),
        FminS => format!("fmin.s\t{},{},{}", fr.0, fr.1, fr.2),
        FmaxS => format!("fmax.s\t{},{},{}", fr.0, fr.1, fr.2),
        FcvtWS => format!("fcvt.w.s\t{},{}{}", rd, fr.1, rm(i.imm)),
        FcvtWuS => format!("fcvt.wu.s\t{},{}{}", rd, fr.1, rm(i.imm)),
        FcvtSW => format!("fcvt.s.w\t{},{}{}", fr.0, rs1, rm(i.imm)),
        FcvtSWu => format!("fcvt.s.wu\t{},{}{}", fr.0, rs1, rm(i.imm)),
        FmvXW => format!("fmv.x.w\t{},{}", rd, fr.1),
        FmvWX => format!("fmv.w.x\t{},{}", fr.0, rs1),
        FclassS => format!("fclass.s\t{},{}", rd, fr.1),
        FeqS | FltS | FleS => format!("{}\t{},{},{}", match i.op { FeqS => "feq.s", FltS => "flt.s", _ => "fle.s" }, rd, fr.1, fr.2),
        Sh1add | Sh2add | Sh3add | Andn | Orn | Xnor | Max | Maxu | Min | Minu | Rol | Ror | Bclr | Bext | Binv | Bset => {
            let n = match i.op { Sh1add => "sh1add", Sh2add => "sh2add", Sh3add => "sh3add", Andn => "andn", Orn => "orn", Xnor => "xnor",
                                 Max => "max", Maxu => "maxu", Min => "min", Minu => "minu", Rol => "rol", Ror => "ror",
                                 Bclr => "bclr", Bext => "bext", Binv => "binv", _ => "bset" };
            format!("{}\t{},{},{}", n, rd, rs1, rs2)
        }
        Clz | Ctz | Cpop | SextB | SextH | ZextH | OrcB | Rev8 => {
            let n = match i.op { Clz => "clz", Ctz => "ctz", Cpop => "cpop", SextB => "sext.b", SextH => "sext.h", ZextH => "zext.h", OrcB => "orc.b", _ => "rev8" };
            format!("{}\t{},{}", n, rd, rs1)
        }
        Rori | Bclri | Bexti | Binvi | Bseti => {
            let n = match i.op { Rori => "rori", Bclri => "bclri", Bexti => "bexti", Binvi => "binvi", _ => "bseti" };
            format!("{}\t{},{},{:#x}", n, rd, rs1, i.imm)
        }
        CmPush => format!("cm.push\t{},-{}", rlist(i.imm as u32 & 0xf), i.imm >> 8),
        CmPop | CmPopret | CmPopretz => format!("{}\t{},{}", match i.op { CmPop => "cm.pop", CmPopret => "cm.popret", _ => "cm.popretz" }, rlist(i.imm as u32 & 0xf), i.imm >> 8),
        CmMvsa01 => format!("cm.mvsa01\t{},{}", rs1, rs2),
        CmMva01s => format!("cm.mva01s\t{},{}", rs1, rs2),
        LpStarti => format!("esp.lp.starti\t{},{}", i.rd, (i.imm as u32).wrapping_sub(pc_of(i)) as i32),
        LpEndi => format!("esp.lp.endi\t{},{}", i.rd, (i.imm as u32).wrapping_sub(pc_of(i)) as i32),
        LpCount => format!("esp.lp.count\t{},{}", i.rd, rs1),
        LpCounti => format!("esp.lp.counti\t{},{}", i.rd, i.imm),
        LpSetup => format!("esp.lp.setup\t{},{},{}", i.rd, rs1, (i.imm as u32).wrapping_sub(pc_of(i)) as i32),
        LpSetupi => format!("esp.lp.setupi\t{},{},{}", i.rd, i.raw >> 20, (i.imm as u32).wrapping_sub(pc_of(i)) as i32),
        // without a core to say which, the newer table, then the older
        Pie => crate::pie::lookup(crate::pie::PieVersion::V2p2, i.raw).or_else(|| crate::pie::lookup(crate::pie::PieVersion::V2p1, i.raw))
            .map_or_else(|| m("unimp"), |op| crate::pie::format(op, i.raw)),
        CmJt => format!("cm.jt\t{}", i.imm),
        CmJalt => format!("cm.jalt\t{}", i.imm),
        Illegal => m("unimp"),
        Lui => format!("lui\t{},{:#x}", rd, (i.imm as u32) >> 12),
        Auipc => format!("auipc\t{},{:#x}", rd, (i.imm as u32) >> 12),
        Jal => if i.rd == 0 { format!("j\t{:x}", i.imm as u32) } else if i.rd == 1 { format!("jal\t{:x}", i.imm as u32) } else { format!("jal\t{},{:x}", rd, i.imm as u32) },
        Jalr => match (i.rd, i.imm) {
            (0, 0) if i.rs1 == 1 => m("ret"),
            (0, 0) => format!("jr\t{}", rs1),
            (1, 0) => format!("jalr\t{}", rs1),
            (1, _) => format!("jalr\t{}({})", i.imm, rs1),
            (0, _) => format!("jr\t{}({})", i.imm, rs1),
            (_, 0) => format!("jalr\t{},{}", rd, rs1),
            _ => format!("jalr\t{},{}({})", rd, i.imm, rs1),
        },
        Beq | Bne | Blt | Bge | Bltu | Bgeu => {
            let n = match i.op { Beq => "beq", Bne => "bne", Blt => "blt", Bge => "bge", Bltu => "bltu", _ => "bgeu" };
            // (bge zero,zero is blez zero to objdump, blt zero,zero bltz zero)
            if i.rs2 == 0 && !(i.op == Bge && i.rs1 == 0) {
                let z = match i.op { Beq => Some("beqz"), Bne => Some("bnez"), Blt => Some("bltz"), Bge => Some("bgez"), _ => None };
                if let Some(z) = z { return format!("{}\t{},{:x}", z, rs1, i.imm as u32); }
            }
            if i.rs1 == 0 && matches!(i.op, Blt | Bge) {
                return format!("{}\t{},{:x}", if i.op == Blt { "bgtz" } else { "blez" }, rs2, i.imm as u32);
            }
            format!("{}\t{},{},{:x}", n, rs1, rs2, i.imm as u32)
        }
        Lb | Lh | Lw | Lbu | Lhu => {
            let n = match i.op { Lb => "lb", Lh => "lh", Lw => "lw", Lbu => "lbu", _ => "lhu" };
            format!("{}\t{},{}({})", n, rd, i.imm, rs1)
        }
        Sb | Sh | Sw => {
            let n = match i.op { Sb => "sb", Sh => "sh", _ => "sw" };
            format!("{}\t{},{}({})", n, rs2, i.imm, rs1)
        }
        Addi => match (i.rd, i.rs1, i.imm) {
            (0, 0, 0) => m("nop"),
            (_, 0, _) => format!("li\t{},{}", rd, i.imm),
            (_, _, 0) => format!("mv\t{},{}", rd, rs1),
            _ => format!("addi\t{},{},{}", rd, rs1, i.imm),
        },
        Slti => format!("slti\t{},{},{}", rd, rs1, i.imm),
        Sltiu => if i.imm == 1 { format!("seqz\t{},{}", rd, rs1) } else { format!("sltiu\t{},{},{}", rd, rs1, i.imm) },
        Xori => if i.imm == -1 { format!("not\t{},{}", rd, rs1) } else { format!("xori\t{},{},{}", rd, rs1, i.imm) },
        Ori => format!("ori\t{},{},{}", rd, rs1, i.imm),
        Andi => if i.imm == 255 { format!("zext.b\t{},{}", rd, rs1) } else { format!("andi\t{},{},{}", rd, rs1, i.imm) },
        Slli => format!("slli\t{},{},{:#x}", rd, rs1, i.imm),
        Srli => format!("srli\t{},{},{:#x}", rd, rs1, i.imm),
        Srai => format!("srai\t{},{},{:#x}", rd, rs1, i.imm),
        // c.mv expands to add rd, x0, rs2, which objdump prints as mv; a 32-bit one stays add
        Add => if i.rs1 == 0 && i.comp == Comp::Mv { format!("mv\t{},{}", rd, rs2) } else { format!("add\t{},{},{}", rd, rs1, rs2) },
        Sub => if i.rs1 == 0 { format!("neg\t{},{}", rd, rs2) } else { format!("sub\t{},{},{}", rd, rs1, rs2) },
        Sltu => if i.rs1 == 0 { format!("snez\t{},{}", rd, rs2) } else { format!("sltu\t{},{},{}", rd, rs1, rs2) },
        Sll => format!("sll\t{},{},{}", rd, rs1, rs2),
        Slt if i.rs1 == 0 => format!("sgtz\t{},{}", rd, rs2),
        Slt if i.rs2 == 0 => format!("sltz\t{},{}", rd, rs1),
        Slt => format!("slt\t{},{},{}", rd, rs1, rs2),
        Xor => format!("xor\t{},{},{}", rd, rs1, rs2),
        Srl => format!("srl\t{},{},{}", rd, rs1, rs2),
        Sra => format!("sra\t{},{},{}", rd, rs1, rs2),
        Or => format!("or\t{},{},{}", rd, rs1, rs2),
        And => format!("and\t{},{},{}", rd, rs1, rs2),
        Mul => format!("mul\t{},{},{}", rd, rs1, rs2),
        Mulh => format!("mulh\t{},{},{}", rd, rs1, rs2),
        Mulhsu => format!("mulhsu\t{},{},{}", rd, rs1, rs2),
        Mulhu => format!("mulhu\t{},{},{}", rd, rs1, rs2),
        Div => format!("div\t{},{},{}", rd, rs1, rs2),
        Divu => format!("divu\t{},{},{}", rd, rs1, rs2),
        Rem => format!("rem\t{},{},{}", rd, rs1, rs2),
        Remu => format!("remu\t{},{},{}", rd, rs1, rs2),
        LrW | ScW | AmoSwapW | AmoAddW | AmoXorW | AmoAndW | AmoOrW | AmoMinW | AmoMaxW | AmoMinuW | AmoMaxuW => {
            let n = match i.op { LrW => "lr.w", ScW => "sc.w", AmoSwapW => "amoswap.w", AmoAddW => "amoadd.w", AmoXorW => "amoxor.w", AmoAndW => "amoand.w",
                                 AmoOrW => "amoor.w", AmoMinW => "amomin.w", AmoMaxW => "amomax.w", AmoMinuW => "amominu.w", _ => "amomaxu.w" };
            let sfx = match i.imm & 3 { 3 => ".aqrl", 2 => ".aq", 1 => ".rl", _ => "" };
            if i.op == LrW { format!("{}{}\t{},({})", n, sfx, rd, rs1) } else { format!("{}{}\t{},{},({})", n, sfx, rd, rs2, rs1) }
        }
        // pred in bits 27:24, succ in 23:20 (i, o, r, w), fm in 31:28: objdump omits iorw,iorw
        Fence => {
            let (fm, pred, succ) = ((i.raw >> 28) & 0xf, (i.raw >> 24) & 0xf, (i.raw >> 20) & 0xf);
            let set = |b: u32| ["i", "o", "r", "w"].iter().enumerate().filter(|(k, _)| b & (8 >> k) != 0).map(|(_, c)| *c).collect::<String>();
            if fm == 8 && pred == 3 && succ == 3 { m("fence.tso") }
            else if pred == 0xf && succ == 0xf { m("fence") }
            else { format!("fence\t{},{}", set(pred), set(succ)) }
        }
        FenceI => m("fence.i"),
        Ecall => m("ecall"),
        Ebreak => m("ebreak"),
        Mret => m("mret"),
        Wfi => m("wfi"),
        Csrrw | Csrrs | Csrrc | Csrrwi | Csrrsi | Csrrci => {
            let n = csr_name(i.imm as u32);
            let imm5 = i.rs1;
            match i.op {
                // the F CSRs have their own pseudo-instructions
                Csrrs if i.rs1 == 0 && matches!(i.imm, 1..=3) => format!("{}\t{}", ["", "frflags", "frrm", "frcsr"][i.imm as usize], rd),
                Csrrw if matches!(i.imm, 1..=3) && i.rd == 0 => format!("{}\t{}", ["", "fsflags", "fsrm", "fscsr"][i.imm as usize], rs1),
                Csrrw if matches!(i.imm, 1..=3) => format!("{}\t{},{}", ["", "fsflags", "fsrm", "fscsr"][i.imm as usize], rd, rs1),
                Csrrwi if matches!(i.imm, 1..=2) && i.rd == 0 => format!("{}\t{}", ["", "fsflagsi", "fsrmi"][i.imm as usize], imm5),
                Csrrwi if matches!(i.imm, 1..=2) => format!("{}\t{},{}", ["", "fsflagsi", "fsrmi"][i.imm as usize], rd, imm5),
                Csrrw if i.rd == 0 => format!("csrw\t{},{}", n, rs1),
                // the Zicntr reads have their own pseudo-instructions
                Csrrs if i.rs1 == 0 && matches!(i.imm, 0xc00..=0xc02 | 0xc80..=0xc82) => format!("rd{}\t{}", n, rd),
                Csrrs if i.rs1 == 0 => format!("csrr\t{},{}", rd, n),
                Csrrs if i.rd == 0 => format!("csrs\t{},{}", n, rs1),
                Csrrc if i.rd == 0 => format!("csrc\t{},{}", n, rs1),
                Csrrwi if i.rd == 0 => format!("csrwi\t{},{}", n, imm5),
                Csrrsi if i.rd == 0 => format!("csrsi\t{},{}", n, imm5),
                Csrrci if i.rd == 0 => format!("csrci\t{},{}", n, imm5),
                Csrrw => format!("csrrw\t{},{},{}", rd, n, rs1),
                Csrrs => format!("csrrs\t{},{},{}", rd, n, rs1),
                Csrrc => format!("csrrc\t{},{},{}", rd, n, rs1),
                Csrrwi => format!("csrrwi\t{},{},{}", rd, n, imm5),
                Csrrsi => format!("csrrsi\t{},{},{}", rd, n, imm5),
                _ => format!("csrrci\t{},{},{}", rd, n, imm5),
            }
        }
    }
}

pub fn format_compressed(i: &Insn) -> String {
    let (rd, rs1, rs2) = (r(i.rd), r(i.rs1), r(i.rs2));
    match i.comp {
        Comp::Addi4spn => format!("c.addi4spn\t{},sp,{}", rd, i.imm),
        Comp::Lw => format!("c.lw\t{},{}({})", rd, i.imm, rs1),
        Comp::Sw => format!("c.sw\t{},{}({})", rs2, i.imm, rs1),
        Comp::Nop => if i.imm != 0 { format!("c.nop\t{}", i.imm) } else { "c.nop".to_string() },
        Comp::Addi => format!("c.addi\t{},{}", rd, i.imm),
        Comp::Jal => format!("c.jal\t{:x}", i.imm as u32),
        Comp::Li => format!("c.li\t{},{}", rd, i.imm),
        Comp::Addi16sp => format!("c.addi16sp\tsp,{}", i.imm),
        Comp::Lui => format!("c.lui\t{},{:#x}", rd, ((i.imm as u32) >> 12) & 0xfffff),
        Comp::Srli => format!("c.srli\t{},{:#x}", rd, i.imm),
        Comp::Srai => format!("c.srai\t{},{:#x}", rd, i.imm),
        Comp::Andi => format!("c.andi\t{},{}", rd, i.imm),
        Comp::Sub => format!("c.sub\t{},{}", rd, rs2),
        Comp::Xor => format!("c.xor\t{},{}", rd, rs2),
        Comp::Or => format!("c.or\t{},{}", rd, rs2),
        Comp::And => format!("c.and\t{},{}", rd, rs2),
        Comp::J => format!("c.j\t{:x}", i.imm as u32),
        Comp::Beqz => format!("c.beqz\t{},{:x}", rs1, i.imm as u32),
        Comp::Bnez => format!("c.bnez\t{},{:x}", rs1, i.imm as u32),
        Comp::Slli => format!("c.slli\t{},{:#x}", rd, i.imm),
        Comp::Lwsp => format!("c.lwsp\t{},{}(sp)", rd, i.imm),
        Comp::Jr => format!("c.jr\t{}", rs1),
        Comp::Mv => format!("c.mv\t{},{}", rd, rs2),
        Comp::Ebreak => "c.ebreak".to_string(),
        Comp::Jalr => format!("c.jalr\t{}", rs1),
        Comp::Add => format!("c.add\t{},{}", rd, rs2),
        Comp::Swsp => format!("c.swsp\t{},{}(sp)", rs2, i.imm),
        Comp::Flw => format!("c.flw\t{},{}({})", f(i.rd), i.imm, rs1),
        Comp::Fsw => format!("c.fsw\t{},{}({})", f(i.rs2), i.imm, rs1),
        Comp::Flwsp => format!("c.flwsp\t{},{}(sp)", f(i.rd), i.imm),
        Comp::Fswsp => format!("c.fswsp\t{},{}(sp)", f(i.rs2), i.imm),
        Comp::Lbu => format!("c.lbu\t{},{}({})", rd, i.imm, rs1),
        Comp::Lhu => format!("c.lhu\t{},{}({})", rd, i.imm, rs1),
        Comp::Lh => format!("c.lh\t{},{}({})", rd, i.imm, rs1),
        Comp::Sb => format!("c.sb\t{},{}({})", rs2, i.imm, rs1),
        Comp::Sh => format!("c.sh\t{},{}({})", rs2, i.imm, rs1),
        Comp::ZextB => format!("c.zext.b\t{}", rd),
        Comp::SextB => format!("c.sext.b\t{}", rd),
        Comp::ZextH => format!("c.zext.h\t{}", rd),
        Comp::SextH => format!("c.sext.h\t{}", rd),
        Comp::Not => format!("c.not\t{}", rd),
        Comp::Mul => format!("c.mul\t{},{}", rd, rs2),
        Comp::None => format(i),
    }
}
