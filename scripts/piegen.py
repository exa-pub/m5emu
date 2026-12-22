#!/usr/bin/env python3
"""piegen.py LLVM_DIR [RISCV_OUT XTENSA_OUT]: generate the PIE opcode tables of riscv-rv32 and
xtensa-lx7 (`crates/core/{riscv-rv32,xtensa-lx7}/src/pie_table.rs` by default) from the TableGen
description in Espressif's LLVM fork, which is under Apache-2.0 WITH LLVM-exception:
https://github.com/espressif/llvm-project at LLVM_COMMIT below, the files in TD_FILES.

LLVM_DIR is a directory holding those files (any layout below it); `piegen.py --fetch DIR`
downloads them at the pinned commit. The same input gives the same output: after moving the
commit, rerun and review the diff.

The ESP32-P4 and ESP32-S31 (Xesppie, RISCVInstrInfoESPV.td):
- PIE version: the base class (`EspVInst` = xespv2p1, the ESP32-P4 before v3; `Esp32V2P2Inst` =
  xespv2p2, the P4 v3; `Esp32V3P0Inst` = xespv3p0, which no chip here has), RISCVInstrFormatsESP.td.
- Mnemonic and operand order: the AsmString. Match and mask: the constant bits of `Inst`;
  operand fields: the `Inst{..} = op{..}` pieces (a tied operand, `$rs1r = $rs1`, is its twin's).
- Operand kind by its type: QR is a Q register, and so are QR_64_LO/QR_64_HI, the 64-bit halves
  of the Q register the field names; GPRPIE is one of x8..x15, x24..x31 (bit 3 implied,
  DecodeGPRPIERegisterClass); FPR32PIE likewise f8..f15, f24..f31; GPR a full 5-bit field.
- Immediates: `offset_R_S` are signed with step S, `select_N` unsigned (their predicates in
  RISCVESPOperands.td: the range and `(Imm & (S-1)) == 0`).
- `sat` and `rm` are optional operands (`IsOptional`) whose defaults are 1 and 7
  (`defaultSATOp`, `defaultRMOp` in RISCVAsmParser.cpp). The table follows GNU objdump, which
  leaves an optional operand out when it has its default: each such instruction gets rows with
  the defaults fixed and the operands left out, before its general row.
Rows keep the order of the .td file, the more specific rows of an instruction first.

The ESP32-S3 (XtensaS3DSPInstrInfo.td, and the four `ee.*` GPIO instructions of
XtensaInstrInfo.td): length from the base class (24 or 32 bits), operands and fields as above;
operands are named as in the TRM, which LLVM does but for the GPIO instructions' `t`, `s` (an
output au, inputs as then ax) and TRM_NAMES. Immediates: `offset_R_S` signed or not by their range,
step S. `ld.qr` and `st.qr` are not in LLVM; their layouts are the ESP32-S3 TRM's (v1.8,
§ 1.8 "LD.QR", "ST.QR"), written out in TRM_ONLY below, as is `mv.qr`, from the S3 core's
opcode table that binutils and QEMU share (espressif/qemu esp-develop-9.2.2-20261109,
target/xtensa/core-esp32s3/xtensa-modules.inc.c `Opcode_mv_qr_Slot_inst_encode`,
`Field_fld_mv_qr_a/b`). What each instruction does (`Kind`) is
this project's, by mnemonic (`xtensa_kind`). Rows are sorted by mnemonic."""
import os, re, sys, urllib.request

LLVM_COMMIT = '132eafa3c5f28c4e78df0a51b820c2577c937e0a'
TD_FILES = ['llvm/lib/Target/RISCV/RISCVInstrInfoESPV.td',
            'llvm/lib/Target/RISCV/RISCVInstrFormatsESP.td',
            'llvm/lib/Target/RISCV/RISCVESPOperands.td',
            'llvm/lib/Target/Xtensa/XtensaS3DSPInstrInfo.td',
            'llvm/lib/Target/Xtensa/XtensaInstrInfo.td',
            'llvm/lib/Target/Xtensa/XtensaInstrFormats.td',
            'llvm/lib/Target/Xtensa/XtensaOperands.td']
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
RISCV_VERSIONS = {'EspVInst': '2P1', 'Esp32V2P2Inst': '2P2', 'Esp32V3P0Inst': '3P0'}
OPTIONAL_DEFAULT = {'sat': 1, 'rm': 7}


def fetch(dest):
    for f in TD_FILES:
        url = f'https://raw.githubusercontent.com/espressif/llvm-project/{LLVM_COMMIT}/{f}'
        path = os.path.join(dest, f)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with urllib.request.urlopen(url) as r, open(path, 'wb') as o:
            o.write(r.read())
        print('fetched', f)


def read(root, name):
    for d, _, files in os.walk(root):
        if name in files:
            return open(os.path.join(d, name)).read()
    sys.exit(f'{name} not found below {root}; `piegen.py --fetch {root}` gets it')


# ---- a reader for the subset of TableGen these files use ----

def skip_string(s, i):
    j = i + 1
    while s[j] != '"':
        j += 2 if s[j] == '\\' else 1
    return j + 1


def match_close(s, i, open_, close):
    """Index after the bracket that closes s[i] (== open_), skipping strings and `[{ }]`."""
    depth = 0
    while i < len(s):
        if s[i] == '"':
            i = skip_string(s, i); continue
        if s.startswith('[{', i):
            i = s.index('}]', i) + 2; continue
        if s[i] == open_:
            depth += 1
        elif s[i] == close:
            depth -= 1
            if depth == 0:
                return i + 1
        i += 1
    raise ValueError('unbalanced')


def split_top(s):
    """Split s at commas outside brackets and strings."""
    out, depth, cur, i = [], 0, '', 0
    while i < len(s):
        c = s[i]
        if c == '"':
            j = skip_string(s, i); cur += s[i:j]; i = j; continue
        if c in '(<[{': depth += 1
        elif c in ')>]}': depth -= 1
        if c == ',' and depth == 0:
            out.append(cur.strip()); cur = ''
        else:
            cur += c
        i += 1
    if cur.strip():
        out.append(cur.strip())
    return out


def records(text):
    """(kind, name, params, base, args, body) of each `class` and `def` with a superclass; a
    `let ... in` before it is part of the body."""
    text = re.sub(r'//[^\n]*', '', text)
    for m in re.finditer(r'^\s*(let [^\n]* in\s*)?(class|def)\s+(\w+)\s*', text, re.M):
        let, kind, name, i = m.group(1) or '', m.group(2), m.group(3), m.end()
        params = []
        if text[i] == '<':
            j = match_close(text, i, '<', '>')
            params = [p.split('=')[0].split()[-1] for p in split_top(text[i + 1:j - 1])]
            i = j
        while text[i].isspace(): i += 1
        if text[i] != ':':
            continue
        b = re.compile(r':\s*(\w+)\s*').match(text, i)
        base, i = b.group(1), b.end()
        args = []
        if text[i] == '<':
            j = match_close(text, i, '<', '>')
            args = split_top(text[i + 1:j - 1])
            i = j
        rest = re.compile(r'[^{;]*').match(text, i).end()
        body = text[rest + 1:match_close(text, rest, '{', '}') - 1] if text[rest] == '{' else ''
        yield kind, name, params, base, args, let + body


def instructions(texts, roots):
    """The defs deriving from one of `roots` (class name -> its params), each as
    dict(name, root, rootargs (by param), mnem, ops [(operand, type, pieces)], match, mask, width).
    pieces are (instruction bit, operand bit, width) runs."""
    classes, out = {}, []
    recs = [r for t in texts for r in records(t)]
    for kind, name, params, base, args, body in recs:
        if kind == 'class':
            classes[name] = (params, base, args, body)
    for kind, name, params, base, args, body in recs:
        if kind != 'def':
            continue
        scopes = [({}, body)]           # (template bindings, body), most derived first
        while base not in roots:
            if base not in classes:
                break
            cparams, cbase, cargs, cbody = classes[base]
            bind = dict(zip(cparams, args))
            scopes.append((bind, cbody))
            args = [bind.get(a, a) for a in cargs]
            base = cbase
        if base not in roots:
            continue
        rootargs = dict(zip(roots[base], args))
        lets = {}
        for _, b in reversed(scopes):   # a derived `let x = ...` overrides its base's
            for k, v in re.findall(r'let\s+(\w+)\s*=\s*([^;,]+?)\s*(?:;|,|\bin\b)', b):
                lets[k] = v
        inst, bits = {}, {}
        for bind, b in reversed(scopes):
            for w, f in re.findall(r'bits<(\d+)>\s+(\w+);', b):
                bits[f] = int(w)

            def bit(expr, k, depth=0):
                expr = expr.strip()
                assert depth < 8, (name, expr)
                if re.fullmatch(r'(0x[0-9a-fA-F]+|0b[01]+|\d+)', expr):
                    return (int(expr, 0) >> k) & 1
                r = re.fullmatch(r'(\w+)\{(\d+)(?:-(\d+))?\}', expr)
                n, lo = (r.group(1), int(r.group(3) or r.group(2))) if r else (expr, 0)
                if n in bind:
                    return bit(bind[n], lo + k, depth + 1)
                if n in lets and n not in ('Inst',):
                    return bit(lets[n], lo + k, depth + 1)
                return (n, lo + k)
            for hi, lo, rhs in re.findall(r'let Inst\{(\d+)(?:-(\d+))?\}\s*=\s*([^;]+);', b):
                hi = int(hi); lo = int(lo) if lo else hi
                for k in range(hi - lo + 1):
                    inst[lo + k] = bit(rhs, k)
        if not inst:                    # a pseudo-instruction
            continue
        width = max(inst) + 1
        assert sorted(inst) == list(range(width)), (name, sorted(set(range(width)) - set(inst)))
        # tied operands (`Constraints = "$rs1r = $rs1"`) are encoded as their twin
        tied = {}
        for _, b in scopes:
            for c in re.findall(r'Constraints\s*=\s*"([^"]*)"', b):
                tied.update(re.findall(r'\$(\w+)\s*=\s*\$(\w+)', c))
        match = sum(v << k for k, v in inst.items() if isinstance(v, int))
        mask = sum(1 << k for k, v in inst.items() if isinstance(v, int))
        fields = {}
        for k, v in sorted(inst.items()):
            if not isinstance(v, int):
                fields.setdefault(v[0], []).append((k, v[1]))
        asm = rootargs['asmstr'].strip().strip('"')
        parts = re.split(r'\\t|\s', asm, maxsplit=1)
        mnem, opstr = parts[0], parts[1] if len(parts) > 1 else ''
        types = dict((n, t) for t, n in re.findall(r'(\w+):\$(\w+)', rootargs['outs'] + ' ' + rootargs['ins']))
        outs = re.findall(r':\$(\w+)', rootargs['outs'])
        ops = []
        for o in re.findall(r'\$(\w+)', opstr):
            src = o if o in fields else tied.get(o, o)
            ops.append((o, types[o], runs(fields.get(src, [])), bits.get(src), o in outs))
        out.append(dict(name=name, root=base, rootargs=rootargs, mnem=mnem, ops=ops,
                        match=match, mask=mask, width=width))
    return out


def runs(bits):
    """[(instruction bit, operand bit)] -> runs (instruction bit, operand bit, width)."""
    out = []
    for ib, fb in sorted(bits):
        if out and out[-1][0] + out[-1][2] == ib and out[-1][1] + out[-1][2] == fb:
            out[-1] = (out[-1][0], out[-1][1], out[-1][2] + 1)
        else:
            out.append((ib, fb, 1))
    return out


def immediates(text):
    """Immediate operand types: name -> (signed, scale, lo, hi) from their range predicates."""
    imms = {}
    for m in re.finditer(r'def (\w+)\s*:\s*Immediate<i32, \[\{ return \(?Imm >= (-?\d+) && Imm <= (-?\d+)\)?'
                         r'(?: && \(\(Imm & (0x[0-9a-f]+)\) == 0\))?; \}\]', text):
        name, lo, hi, align = m.group(1), int(m.group(2)), int(m.group(3)), m.group(4)
        imms[name] = (lo < 0, int(align, 16) + 1 if align else 1, lo, hi)
    for m in re.finditer(r'def (\w+)\s*:\s*RISCV([SU])ImmOp<(\d+)>', text):
        imms.setdefault(m.group(1), (m.group(2) == 'S', 1, None, None))
    return imms


def check_range(t, imm, width):
    signed, scale, lo, hi = imm
    if lo is None:
        return
    want = (-(1 << (width - 1)) * scale, ((1 << (width - 1)) - 1) * scale) if signed else (0, ((1 << width) - 1) * scale)
    assert (lo, hi) == want, (t, width, lo, hi)


# ---- riscv-rv32 ----

FNS = {}


def extract_fn(pieces, signed=False, width=None, scale=1, orbits=0):
    """A Rust fn over `x: i32` assembling an operand from its pieces."""
    pieces = sorted(pieces, key=lambda p: -p[1])
    terms = [f'((((x as u32) >> {ib}) & {(1 << w) - 1:#x}) << {fb})' for ib, fb, w in pieces]
    e = ' | '.join(terms) if terms else '0'
    name = 'f_' + '_'.join(f'{ib}x{w}s{fb}' for ib, fb, w in pieces)
    if orbits:
        e = f'({e}) | {orbits:#x}'; name += f'_or{orbits}'
    if signed:
        sh = 32 - width
        e = f'(((({e}) << {sh}) as i32) >> {sh})'; name += f'_s{width}'
    else:
        e = f'(({e}) as i32)'
    if scale != 1:
        e = f'{e} * {scale}'; name += f'_x{scale}'
    FNS[name] = e
    return name


def riscv_args(ops, imms):
    a = []
    for o, t, pieces, width, _ in ops:
        if t in ('QR', 'QR_64_LO', 'QR_64_HI'):
            a.append(f'Arg::Q({extract_fn(pieces)})')
        elif t == 'GPRPIE':
            a.append(f'Arg::X({extract_fn(pieces)})')
        elif t == 'FPR32PIE':
            a.append(f'Arg::F({extract_fn(pieces, orbits=8)})')
        elif t == 'GPR':
            a.append(f'Arg::R({extract_fn(pieces)})')
        elif t == 'sat':
            a.append(f'Arg::Sat({extract_fn(pieces)})')
        elif t == 'rm':
            a.append(f'Arg::Rm({extract_fn(pieces)})')
        elif t in imms:
            check_range(t, imms[t], width)
            signed, scale, _, _ = imms[t]
            a.append(f'Arg::Imm({extract_fn(pieces, signed, width, scale)})')
        else:
            sys.exit(f'operand type {t} has no kind')
    return a


def riscv_rows(insn, imms):
    """The instruction's rows, optional operands at their defaults left out first."""
    opt = [k for k, op in enumerate(insn['ops']) if op[1] in OPTIONAL_DEFAULT]
    out = []
    for n in range(1 << len(opt)):
        fixed = [opt[k] for k in range(len(opt)) if not (n >> k) & 1]
        match, mask = insn['match'], insn['mask']
        for k in fixed:
            _, t, pieces, _, _ = insn['ops'][k]
            for ib, fb, w in pieces:
                mask |= ((1 << w) - 1) << ib
                match |= ((OPTIONAL_DEFAULT[t] >> fb) & ((1 << w) - 1)) << ib
        ops = [op for k, op in enumerate(insn['ops']) if k not in fixed]
        out.append((len(fixed), insn['mnem'], match, mask, riscv_args(ops, imms)))
    return sorted(out, key=lambda r: -r[0])


def riscv(root, dest):
    imms = immediates(read(root, 'RISCVESPOperands.td'))
    fmt = read(root, 'RISCVInstrFormatsESP.td')
    for b, v in RISCV_VERSIONS.items():     # the base classes still name the decoder tables we expect
        assert re.search(rf'class {b}<.*?"ESPV{v}"', fmt, re.S), b
    roots = {b: ['outs', 'ins', 'asmstr', 'pattern'] for b in RISCV_VERSIONS}
    insns = instructions([read(root, 'RISCVInstrInfoESPV.td')], roots)
    # one encoding defined more than once (codegen-only twins, the 64-bit register-half
    # variants) decodes as its first definition
    seen, uniq = set(), []
    for i in insns:
        key = (i['root'], i['mnem'], i['match'], i['mask'], tuple((o, tuple(p)) for o, _, p, _, _ in i['ops']))
        if key not in seen:
            seen.add(key); uniq.append(i)
    out = ['//! Generated by `scripts/piegen.py` from the TableGen description in Espressif\'s LLVM fork',
           f'//! (espressif/llvm-project {LLVM_COMMIT}, `llvm/lib/Target/RISCV/`',
           '//! `RISCVInstrInfoESPV.td`, `RISCVInstrFormatsESP.td`, `RISCVESPOperands.td`; Apache-2.0 WITH',
           '//! LLVM-exception): the PIE instructions of xespv2p1, xespv2p2 and xespv3p0 with their match and',
           '//! mask words and operand formats, in that file\'s order, each one\'s rows with optional operands',
           '//! at their defaults left out first. Do not edit; regenerate.',
           '#![allow(unused_parens, dead_code)]', 'use super::{Arg, PieOp};', '']
    for v in ('2P1', '2P2', '3P0'):
        out.append(f'pub static TABLE_{v}: &[PieOp] = &[')
        for i in uniq:
            if RISCV_VERSIONS[i['root']] != v:
                continue
            assert i['width'] == 32, i['name']
            for _, mnem, match, mask, a in riscv_rows(i, imms):
                out.append(f'    PieOp {{ name: "{mnem}", match_: {match:#010x}, mask: {mask:#010x}, args: &[{", ".join(a)}] }},')
        out.append('];\n')
    for f, e in sorted(FNS.items()):
        out.append(f'fn {f}(x: i32) -> i32 {{ {e} }}')
    open(dest, 'w').write('\n'.join(out) + '\n')
    print(dest, len(uniq), 'instructions')


# ---- xtensa-lx7 ----

# Not in LLVM: the ESP32-S3 TRM v1.8, § 1.8, "LD.QR" and "ST.QR", Instruction Word (24 bits):
# 11 qu[2:1] 1101 qu[0] 010 imm[3:0] as[3:0] 0100 (ST.QR: qs, and 110 for 010); imm is
# -128..112 in steps of 16.
TRM_ONLY = [
    ('ld.qr', 3, 0xcf700f, 0xcd2004, [('qu', 'QR', [(20, 1, 2), (15, 0, 1)]), ('as', 'AR', [(4, 0, 4)]), ('imm', 'offset_16_16', [(8, 0, 4)])]),
    ('st.qr', 3, 0xcf700f, 0xcd6004, [('qs', 'QR', [(20, 1, 2), (15, 0, 1)]), ('as', 'AR', [(4, 0, 4)]), ('imm', 'offset_16_16', [(8, 0, 4)])]),
    # MV.QR qa, qx: 10 qa[2:1] 1111 qa[0] 000 qx[2:1] 0 0 0 qx[0] 0 0100
    ('mv.qr', 3, 0xcf73df, 0x8f0004, [('qa', 'QR', [(20, 1, 2), (15, 0, 1)]), ('qx', 'QR', [(10, 1, 2), (5, 0, 1)])]),
]


# pie.rs reads operands by the TRM's names; the two LLVM names otherwise
TRM_NAMES = {('ee.bitrev', 'ax'): 'as', ('ee.fft.ams.s16.st.incp', 'as0'): 'at'}


def role(op):
    n = op.lower()
    for p, r in (('imm', 'Imm'), ('sel', 'Sel'), ('upd', 'Upd'), ('sar', 'Sar')):
        if n.startswith(p):
            return r
    return n[0].upper() + n[1:]


def xtensa_kind(mn):
    """What the instruction does, by mnemonic: pie.rs's `Kind`."""
    m = mn[3:] if mn.startswith('ee.') else mn
    mode = lambda s: {'ip': 'Mode::Ip', 'xp': 'Mode::Xp', 'incp': 'Mode::Incp', None: 'Mode::None'}[s]
    b = lambda v: str(bool(v)).lower()
    r = lambda p: re.fullmatch(p, m)
    if x := r(r'vld\.128\.(ip|xp)'): return f'Kind::Vld128({mode(x[1])})'
    if x := r(r'vld\.(l|h)\.64\.(ip|xp)'): return f'Kind::Vld64 {{ high: {b(x[1] == "h")}, mode: {mode(x[2])} }}'
    if x := r(r'ld\.128\.usar\.(ip|xp)'): return f'Kind::LdUsar({mode(x[1])})'
    if x := r(r'vldbc\.(8|16|32)(?:\.(ip|xp))?'): return f'Kind::Ldbc {{ w: {x[1]}, mode: {mode(x[2])} }}'
    if r(r'vldhbc\.16\.incp'): return 'Kind::Ldhbc16'
    if x := r(r'ldqa\.(s8|s16|u8|u16)\.128\.(ip|xp)'): return f'Kind::Ldqa {{ w: {x[1][1:]}, signed: {b(x[1][0] == "s")}, mode: {mode(x[2])} }}'
    if r(r'ld\.accx\.ip'): return 'Kind::LdAccx'
    if r(r'st\.accx\.ip'): return 'Kind::StAccx'
    if x := r(r'(ld|st)\.qacc_(h|l)\.(h\.32|l\.128)\.ip'):
        return f'Kind::{"Ld" if x[1] == "ld" else "St"}Qacc {{ h: {b(x[2] == "h")}, high32: {b(x[3] == "h.32")} }}'
    if r(r'ld\.ua_state\.ip'): return 'Kind::LdUa'
    if r(r'st\.ua_state\.ip'): return 'Kind::StUa'
    if x := r(r'(ld|st)f\.(64|128)\.(ip|xp)'): return f'Kind::{x[1].capitalize()}f {{ n: {int(x[2]) // 32}, mode: {mode(x[3])} }}'
    if x := r(r'vst\.128\.(ip|xp)'): return f'Kind::Vst128({mode(x[1])})'
    if x := r(r'vst\.(l|h)\.64\.(ip|xp)'): return f'Kind::Vst64 {{ high: {b(x[1] == "h")}, mode: {mode(x[2])} }}'
    if r(r'movi\.32\.a'): return 'Kind::MoviA'
    if r(r'movi\.32\.q'): return 'Kind::MoviQ'
    if r(r'zero\.q'): return 'Kind::ZeroQ'
    if r(r'zero\.qacc'): return 'Kind::ZeroQacc'
    if r(r'zero\.accx'): return 'Kind::ZeroAccx'
    if x := r(r'mov\.(s8|s16|u8|u16)\.qacc'): return f'Kind::MovQacc {{ w: {x[1][1:]}, signed: {b(x[1][0] == "s")} }}'
    if x := r(r'(andq|orq|xorq|notq)'): return f'Kind::{x[1].capitalize()}'
    if r(r'vsl\.32'): return 'Kind::Vsl32'
    if r(r'vsr\.32'): return 'Kind::Vsr32'
    if r(r'slcxxp\.2q'): return 'Kind::Slcxxp'
    if r(r'slci\.2q'): return 'Kind::Slci'
    if r(r'srci\.2q'): return 'Kind::Srci'
    if r(r'srcxxp\.2q'): return 'Kind::Srcxxp'
    if x := r(r'src\.q(\.qup)?'): return f'Kind::SrcQ {{ qup: {b(x[1])}, ld: Mode::None }}'
    if x := r(r'src\.q\.ld\.(ip|xp)'): return f'Kind::SrcQ {{ qup: false, ld: {mode(x[1])} }}'
    if x := r(r'srcmb\.(s8|s16)\.qacc'): return f'Kind::Srcmb {{ w: {x[1][1:]} }}'
    if r(r'srs\.accx'): return 'Kind::SrsAccx'
    if x := r(r'(vadds|vsubs|vmax|vmin)\.(s8|s16|s32)(?:\.(ld|st)\.incp)?'):
        op = {'vadds': 'ArithOp::Adds', 'vsubs': 'ArithOp::Subs', 'vmax': 'ArithOp::Max', 'vmin': 'ArithOp::Min'}[x[1]]
        return f'Kind::Arith {{ op: {op}, w: {x[2][1:]}, ld: {b(x[3] == "ld")}, st: {b(x[3] == "st")} }}'
    if x := r(r'vmul\.(s8|s16|u8|u16)(?:\.(ld|st)\.incp)?'):
        return f'Kind::Arith {{ op: ArithOp::Mul {{ signed: {b(x[1][0] == "s")} }}, w: {x[1][1:]}, ld: {b(x[2] == "ld")}, st: {b(x[2] == "st")} }}'
    if x := r(r'vcmp\.(eq|lt|gt)\.(s8|s16|s32)'): return f'Kind::Vcmp {{ cmp: Cmp::{x[1].capitalize()}, w: {x[2][1:]} }}'
    if x := r(r'vrelu\.(s8|s16)'): return f'Kind::Vrelu {{ w: {x[1][1:]} }}'
    if x := r(r'vprelu\.(s8|s16)'): return f'Kind::Vprelu {{ w: {x[1][1:]} }}'
    if x := r(r'vzip\.(8|16|32)'): return f'Kind::Vzip {{ w: {x[1]} }}'
    if x := r(r'vunzip\.(8|16|32)'): return f'Kind::Vunzip {{ w: {x[1]} }}'
    if x := r(r'vmulas\.(s8|u8|s16|u16)\.(accx|qacc)(?:\.ld\.(ip|xp)|\.(ldbc)\.incp)?(\.qup)?'):
        ld = 'LdKind::Ldbc' if x[4] else {'ip': 'LdKind::Ip', 'xp': 'LdKind::Xp', None: 'LdKind::None'}[x[3]]
        return f'Kind::Vmulas {{ signed: {b(x[1][0] == "s")}, w: {x[1][1:]}, accx: {b(x[2] == "accx")}, ld: {ld}, qup: {b(x[5])} }}'
    if x := r(r'vsmulas\.(s8|s16)\.qacc(\.ld\.incp)?'): return f'Kind::Vsmulas {{ w: {x[1][1:]}, ld: {b(x[2])} }}'
    if x := r(r'cmul\.s16(?:\.(ld|st)\.incp)?'): return f'Kind::CmulPairs {{ ld: {b(x[1] == "ld")}, st: {b(x[1] == "st")} }}'
    if r(r'srcq\.128\.st\.incp'): return 'Kind::SrcqSt'
    if x := r(r'(wr_mask|set_bit|clr_bit)_gpio_out'): return 'Kind::GpioOut(GpioOp::' + {'wr_mask': 'Mask', 'set_bit': 'Set', 'clr_bit': 'Clear'}[x[1]] + ')'
    if r(r'get_gpio_in'): return 'Kind::GpioIn'
    if x := r(r'fft\.cmul\.s16\.(ld|st)\.xp'): return f'Kind::Cmul {{ store: {b(x[1] == "st")} }}'
    if x := r(r'fft\.ams\.s16\.(ld\.incp|ld\.incp\.uaup|ld\.r32\.decp|st\.incp)'):
        return 'Kind::Ams(AmsMode::' + {'ld.incp': 'LdIncp', 'ld.incp.uaup': 'LdIncpUaup', 'ld.r32.decp': 'LdR32Decp', 'st.incp': 'StIncp'}[x[1]] + ')'
    if r(r'fft\.r2bf\.s16'): return 'Kind::R2bf'
    if r(r'fft\.r2bf\.s16\.st\.incp'): return 'Kind::R2bfSt'
    if r(r'fft\.vst\.r32\.decp'): return 'Kind::VstR32'
    if r(r'bitrev'): return 'Kind::Bitrev'
    if x := r(r'(ld|st)xq\.32'): return f'Kind::Xq {{ store: {b(x[1] == "st")} }}'
    if r(r'ld\.qr'): return 'Kind::LdQr'
    if r(r'st\.qr'): return 'Kind::StQr'
    if r(r'mv\.qr'): return 'Kind::MvQr'
    return 'Kind::Unimpl'


def xtensa(root, dest):
    imms = immediates(read(root, 'XtensaOperands.td'))
    roots = {'XtensaInst': ['size', 'outs', 'ins', 'asmstr', 'pattern']}
    texts = [read(root, n) for n in ('XtensaInstrFormats.td', 'XtensaS3DSPInstrInfo.td')]
    gpio = read(root, 'XtensaInstrInfo.td')
    gpio = gpio[gpio.index('Xtensa ESP32S3 Instructions'):]
    gpio = gpio[:gpio.index('include "XtensaS3DSPInstrInfo.td"')]
    rows = []
    for i in instructions(texts + [gpio], roots):
        if not i['mnem'].startswith('ee.'):
            continue
        n = int(i['rootargs']['size'])
        assert i['width'] == 8 * n, i['name']
        ops, ins_seen = [], 0
        for o, t, pieces, _, is_out in i['ops']:
            if o in ('s', 't'):         # the GPIO instructions' plain RRR fields
                o = 'au' if is_out else ('as', 'ax')[ins_seen]
                ins_seen += not is_out
            ops.append((TRM_NAMES.get((i['mnem'], o), o), t, pieces))
        rows.append((i['mnem'], n, i['mask'], i['match'], ops))
    for mn, n, mask, value, ops in TRM_ONLY:
        assert mn not in (r[0] for r in rows), mn
        rows.append((mn, n, mask, value, ops))
    roles, out_rows = set(), []
    for mn, n, mask, value, ops in sorted(rows):
        fl = []
        for o, t, pieces in ops:
            signed, scale = False, 1
            if t in imms:
                width = max(fb + w for _, fb, w in pieces)
                check_range(t, imms[t], width)
                signed, scale = imms[t][:2]
            elif t not in ('QR', 'AR', 'FPR'):
                sys.exit(f'{mn}: operand type {t} has no kind')
            rl = role(o); roles.add(rl)
            ps = ', '.join(f'({fb + w - 1}, {fb}, {ib})' for ib, fb, w in sorted(pieces, key=lambda p: -p[0]))
            fl.append(f'Field {{ role: Role::{rl}, pieces: &[{ps}], signed: {b2s(signed)}, scale: {scale} }}')
        out_rows.append(f'    PieInsn {{ name: "{mn}", len: {n}, mask: {mask:#x}, value: {value:#x}, fields: &[{", ".join(fl)}], kind: {xtensa_kind(mn)} }},')
    out = ['// Generated by `scripts/piegen.py` from the TableGen description in Espressif\'s LLVM fork',
           f'// (espressif/llvm-project {LLVM_COMMIT}, `llvm/lib/Target/Xtensa/`',
           '// `XtensaS3DSPInstrInfo.td`, the `ee.*` GPIO instructions of `XtensaInstrInfo.td`,',
           '// `XtensaInstrFormats.td`, `XtensaOperands.td`; Apache-2.0 WITH LLVM-exception), and `ld.qr`/`st.qr`',
           '// from the ESP32-S3 TRM v1.8 § 1.8 and `mv.qr` from the S3 core\'s opcode table (QEMU',
           '// target/xtensa/core-esp32s3/xtensa-modules.inc.c): the PIE instructions with their mask, value and fields',
           '// (operand bits hi..lo at instruction bit pos). Do not edit; regenerate.',
           'use crate::pie::*;',
           '#[derive(Clone, Copy, PartialEq, Eq, Debug)]',
           'pub enum Role { ' + ', '.join(sorted(roles)) + ' }', '', '',
           'pub static OPS: &[PieInsn] = &['] + out_rows + ['];']
    open(dest, 'w').write('\n'.join(out) + '\n')
    print(dest, len(out_rows), 'instructions')


def b2s(v):
    return str(bool(v)).lower()


def main():
    if sys.argv[1:2] == ['--fetch'] and len(sys.argv) == 3:
        fetch(sys.argv[2]); return
    if len(sys.argv) not in (2, 4):
        sys.exit(__doc__)
    root = sys.argv[1]
    rv = sys.argv[2] if len(sys.argv) == 4 else os.path.join(ROOT, 'crates/core/riscv-rv32/src/pie_table.rs')
    xt = sys.argv[3] if len(sys.argv) == 4 else os.path.join(ROOT, 'crates/core/xtensa-lx7/src/pie_table.rs')
    riscv(root, rv)
    xtensa(root, xt)


if __name__ == '__main__':
    main()
