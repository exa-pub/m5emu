#!/usr/bin/env python3
"""pietrm.py p4|s3 TRM.txt: run the "Operation" pseudocode of a TRM's PIE chapter itself, and print
what it gives for random states: the expected values of the CPU crates' `pie_trm` tests, which owe
nothing to our implementation.

    pietrm.py p4 esp32-p4.txt > crates/core/riscv-rv32/tests/fixtures/pie_trm.txt    (v1.0, 4.7.2)
    pietrm.py s3 esp32-s3.txt > crates/core/xtensa-lx7/tests/fixtures/pie_trm.txt    (v1.8, 1.8)

The text of https://www.espressif.com/sites/default/files/documentation/esp32-p4_technical_reference_manual_en.pdf
(or esp32-s3_...), a page after another, as pypdfium2 extracts it:

    python3 -c 'import pypdfium2,sys; d=pypdfium2.PdfDocument(sys.argv[1]); [print("<<<PAGE %d>>>" % i, p.get_textpage().get_text_range().replace("\\r",""), sep="\\n") for i, p in enumerate(d)]' TRM.pdf > TRM.txt

Every statement is parsed and evaluated; one this script cannot parse is an error, never skipped.
Where the text is misprinted or leaves something open, `fix` and the comments in `Machine` say what
is taken and why. The operand fields and opcodes come from the crates' pie_table.rs (Espressif's
LLVM, scripts/piegen.py).

Output, a line per case: name, instruction word, the register that points to memory, CFG (P4),
seed, digest. Both sides make the state from the seed (`State.random`, the same generator in the
test) and hash the state after (FNV-1a 64). With PIE_TRM_STATE set the whole state is written
instead; the test reads such a file from PIE_TRM and names the registers that differ.
"""
import re, sys, os

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TABLE = {"p4": os.path.join(ROOT, "crates/core/riscv-rv32/src/pie_table.rs"), "s3": os.path.join(ROOT, "crates/core/xtensa-lx7/src/pie_table.rs")}
CASES, EXPLICIT = 12, 4

# ---------------------------------------------------------------- the TRM's text

def instructions(path, chip="p4"):
    """name -> (syntax, [statement]) of the instruction list, joined over line and page breaks."""
    heading = {"p4": r"4\.7\.2\.\d+ (ESP\.\S+)$", "s3": r"1\.8\.\d+ (EE\.\S+|(?:LD|ST)\.QR)$"}[chip]
    lines = []
    for raw in open(path, encoding="utf-8", errors="replace"):
        s = raw.strip()
        if not s or s.startswith(("<<<PAGE", "Espressif Systems")) or s in ("Submit Documentation Feedback", "GoBack") \
           or re.match(r"ESP32-(P4|S3) TRM|Chapter \d Processor", s): continue
        lines.append(s)
    out, cur, mode = {}, None, None
    for s in lines:
        m = re.match(heading, s)
        if m: cur, mode = out.setdefault(m.group(1).lower(), ["", []]), None; continue
        if cur is None: continue
        if re.match(r"\d+\.\d+(\.\d+)* [A-Z]", s) and mode != "Operation": cur = None; continue     # the next section
        if s.endswith(" Operation") and mode == "Description": s = "Operation"                      # (one heading ran into its text)
        if s in ("Syntax", "Assembler Syntax", "Description", "Operation", "Schedule", "Format", "Instruction Word"): mode = s.split()[-1]; number = 1; continue
        if mode == "Syntax": cur[0] += s
        elif mode == "Operation":
            if s.startswith("Operands Use Def"): mode = None; continue
            m = re.match(r"(\d+)(?: (.*))?$", s)
            if m and int(m.group(1)) == number: cur[1].append(m.group(2) or ""); number += 1
            else: cur[1][-1] += " " + s
    return out

# ---------------------------------------------------------------- the language

TOKEN = re.compile(r"\s*(?:(\d+)[’']?h[0-9a-fA-F]+|[’']?(\d+)[’']?b0+|(0x[0-9a-fA-F]+)|(\d+)|([A-Za-z_]\w*)|(=>|<<|>>|<=|>=|==|\.\.\.|[-+*?:=<>,;()\[\]{}&|~^]))")

def tokens(s):
    s = s.replace("￾", "-").replace("￿", "-").replace("￿", "-").replace("«", "<<").replace("»", ">>").replace("…", "...").replace("−", "-")
    s = re.sub(r"//.*", "", s).replace("’{", "{").replace("'{", "{").rstrip()
    out, i = [], 0
    while i < len(s):
        m = TOKEN.match(s, i)
        if not m: raise SyntaxError(f"{s[i:]!r} in {s!r}")
        i = m.end()
        zeros = m.group(1) or m.group(2)
        if zeros: out.append(("zeros", int(zeros)))
        elif m.group(3): out.append(("num", int(m.group(3), 16)))
        elif m.group(4): out.append(("num", int(m.group(4))))
        elif m.group(5): out.append(("id", m.group(5)))
        else: out.append(("op", m.group(6)))
    return out

class Bits(int):
    """An integer that knows its width: a slice, which `{}` can concatenate and that carries a sign
    only when the instruction works on signed data."""
    width = None
    def __new__(cls, v, width, signed=False):
        v = int(v) & ((1 << width) - 1)
        b = int.__new__(cls, v - (1 << width) if signed and v >> (width - 1) & 1 else v)
        b.width = width
        return b

class Machine:
    """One instruction's run: architectural reads see the state before it, writes go to `new`."""
    def __init__(self, st, operands, signed, rounding, sat):
        self.WIDTH = self.WIDTHS[st.chip]
        self.old, self.new, self.operands, self.signed = st, st.copy(), operands, signed
        self.temp, self.rm, self.sat, self.saturated, self.toks, self.i = {}, rounding, sat, False, [], 0
        self.inexact = False

    # -- storage
    def where(self, name):
        name = {"SAR_BYTES": "SAR_BYTE", "maxt_": "max_t", "rs0": "rs0"}.get(name, name)
        if re.fullmatch(r"tmp\d", name): name = "temp" + name[3:]
        if name == "sel" : name = next(k for k in self.operands if k.startswith("sel"))
        kind, v = self.operands.get(name, (None, None))
        return name, kind, v
    WIDTHS = {"s3": {"QACC_L": 160, "QACC_H": 160, "ACCX": 40, "SAR": 6, "SAR_BYTE": 4, "FFT_BIT_WIDTH": 4, "UA_STATE": 128, "GPIO_OUT": 8, "GPIO_IN": 8},
              "p4": {"QACC_L": 256, "QACC_H": 256, "XACC": 40, "SAR": 6, "SAR_BYTE": 4, "FFT_BIT_WIDTH": 4, "UA_STATE": 128, "CFG": 32}}
    def raw(self, name):
        name, kind, v = self.where(name)
        if kind == "q": return self.old.q[v], 128
        if kind == "x": return self.old.x[v], 32
        if kind == "f": return self.old.f[v], 32
        if kind == "i": return v, None
        if name in self.WIDTH: return self.old.s[name], self.WIDTH[name]
        if name in self.temp: return self.temp[name][0], 256
        raise SyntaxError(f"unknown name {name}")
    def write(self, name, hi, lo, value):
        name, kind, v = self.where(name)
        if hi is None: hi, lo = {"q": 127, "x": 31, "f": 31}.get(kind, self.WIDTH.get(name, 256) - 1), 0
        m = ((1 << (hi - lo + 1)) - 1) << lo
        put = lambda old: old & ~m | (int(value) << lo) & m
        if kind == "q": self.new.q[v] = put(self.new.q[v])
        elif kind == "x":
            if v: self.new.x[v] = put(self.new.x[v])
        elif kind == "f": self.new.f[v] = int(value) & 0xffffffff
        elif name in self.WIDTH: self.new.s[name] = put(self.new.s[name])
        elif lo == 0 and name not in self.temp: self.temp[name] = (int(value), hi + 1)       # a whole temporary keeps its value and sign
        else:
            old, width = self.temp.get(name, (0, 0))
            w = max(width, hi + 1)
            self.temp[name] = (put(old) & (1 << w) - 1, w)

    # -- the parser, evaluating as it goes
    def peek(self, k=0): return self.toks[self.i + k] if self.i + k < len(self.toks) else ("end", None)
    def take(self, op=None):
        t = self.peek()
        if op is not None and t != ("op", op): raise SyntaxError(f"expected {op!r} at {self.toks[self.i:]}")
        self.i += 1
        return t[1]
    def accept(self, *ops):
        t = self.peek()
        if t[0] == "op" and t[1] in ops: self.i += 1; return t[1]
        return None
    def expr(self): return self.ternary()
    def ternary(self):
        c = self.binary(0)
        if self.accept("?"):
            a = self.ternary(); self.take(":"); b = self.ternary()
            return a if c else b
        return c
    LEVELS = [["|"], ["^"], ["&"], ["==", "<=", ">=", "<", ">"], ["<<", ">>"], ["+", "-"], ["*"]]
    def binary(self, lv):
        if lv == len(self.LEVELS): return self.unary()
        a = self.binary(lv + 1)
        while True:
            op = self.accept(*self.LEVELS[lv])
            if not op: return a
            b = self.binary(lv + 1)
            a = self.apply(op, a, b)
    def apply(self, op, a, b):
        x, y = int(a), int(b)
        if y < 0 and op in (">>", "<<"): return 0                         # the branch of ?: not taken
        if op == ">>": return self.shift_right(x, y) if not getattr(a, "cat", False) else x >> y
        if op == "<<": return x << y
        return {"|": lambda: x | y, "^": lambda: x ^ y, "&": lambda: x & y, "==": lambda: x == y, "<=": lambda: x <= y, ">=": lambda: x >= y,
                "<": lambda: x < y, ">": lambda: x > y, "+": lambda: x + y, "-": lambda: x - y, "*": lambda: x * y}[op]()
    def shift_right(self, x, n):
        """`>>` in the rounding mode of the instruction's rm field or CFG.vxrm (Tables 4.4-3 and
        4.4-4: of the ties, half up goes away from zero and half down towards it)."""
        if n == 0: return x
        fl, rest, half = x >> n, x & ((1 << n) - 1), 1 << (n - 1)
        if not rest: return fl
        self.inexact = True
        up = {1: 1, 2: x >= 0, 3: x < 0, 4: rest > half or rest == half and x >= 0, 5: rest > half or rest == half and x < 0, 6: rest > half or rest == half and fl & 1}.get(self.rm, 0)
        return fl + int(bool(up))
    def unary(self):
        if self.accept("-"): return -int(self.unary())
        if self.accept("~"): v = self.unary(); return Bits(~int(v), getattr(v, "width", 32))
        return self.primary()
    def primary(self):
        kind, v = self.peek()
        if kind == "zeros": self.i += 1; return Bits(0, v)
        if kind == "num":
            self.i += 1
            if self.accept("^"):                                     # 2^{31}, 2^39
                if self.accept("{"): e = self.expr(); self.take("}")
                else: e = self.take()
                return v ** int(e)
            return v
        if self.accept("("): e = self.expr(); self.take(")"); return e
        if self.accept("{"): return self.concat()
        if kind != "id": raise SyntaxError(f"at {self.toks[self.i:]}")
        self.i += 1
        if v in ("min", "max"): return self.minmax(v)
        m = re.fullmatch(r"(load|sat_s|wrap|Switch)(\d+)", v)
        if m:
            self.take("(")
            if m.group(1) == "sat_s": e = int(self.expr()); self.take(")"); n = int(m.group(2)); return self.clamp(e, -(1 << n - 1), (1 << n - 1) - 1)
            if m.group(1) == "wrap": e = int(self.expr()); self.take(")"); return Bits(e, int(m.group(2)), True)
            if m.group(1) == "Switch": e = int(self.expr()); self.take(")"); n = int(m.group(2)); return int(format(e, f"0{n}b")[::-1], 2)
            e = self.expr(); self.take(")")
            n = int(m.group(2)) // 8
            return Bits(self.old.load(int(e) & 0xffffffff, n), 8 * n)
        value, width = self.raw(v)
        if self.accept("["):
            hi = int(self.expr())
            lo = int(self.expr()) if self.accept(":", ";") else hi
            self.take("]")
            if width is None: return (value >> lo) & ((1 << (hi - lo + 1)) - 1)
            t = self.temp.get(self.where(v)[0])
            if t and lo == 0 and hi + 1 >= t[1] and hi < 41: return Bits(value, hi + 1, value < 0) if -(1 << hi) <= value < 1 << hi + 1 else value     # the whole of it
            # addresses and shift amounts have no sign (Table 4.7-1: "stores shift value")
            unsigned = re.match(r"vaddr|shf_value|SAR|CFG|UA_", v) or self.where(v)[1] == "x" and (hi in (3, 4, 5) or hi == 31 and not self.x_signed) \
                or self.shift_lanes and v == "qw"
            return Bits(value >> lo, hi - lo + 1, self.signed and not unsigned)
        if width is None: return value
        return Bits(value, width, self.signed and v in ("XACC", "ACCX")) if v not in self.temp else Bits(value, self.temp[v][1], value < 0)
    x_signed = shift_lanes = lane_sat = False
    def clamp(self, v, lo, hi):
        if not self.sat: return v                                       # sat = 0: the low bits
        r = max(lo, min(hi, v))
        self.saturated |= r != v
        return r
    def minmax(self, f):
        self.take("("); args = [self.expr()]
        while self.accept(","):
            if self.accept("..."):                                      # the lanes between the first and the last
                self.take(",")
                width = args[0].width
                last = self.i; self.expr()
                name = self.toks[last][1]
                n = 128 // width
                args = [Bits(self.raw(name)[0] >> (k * width), width, self.signed) for k in range(n)]
            else: args.append(self.expr())
        constant = [t for t in self.toks[self.i - 3:self.i]]
        self.take(")")
        v = (min if f == "min" else max)(args, key=int)
        if constant[-1][0] == "num" or constant[-1] == ("op", "}"):
            if not self.sat: return args[0]                             # sat = 0: no bound
            self.saturated |= v != args[0]
        return v
    def concat(self):
        """{a, b, ...}, {24{x}}, {x << 3}: the parts from the highest bits down."""
        parts = []
        while True:
            if self.lane_sat and self.peek() == ("op", "("):                    # a lane computed in the braces
                v = self.expr(); parts.append(Bits(self.clamp(int(v), -(1 << 15), (1 << 15) - 1), 16))
            elif self.peek()[0] == "num" and self.peek(1) == ("op", "{"):
                n = self.take(); self.take("{"); start = self.i
                v = self.expr(); self.take("}")
                v = Bits(0, 1) if not isinstance(v, Bits) else v
                parts += [v] * n
            elif self.peek() == ("op", "{") : self.take(); parts.append(self.concat())
            else: parts.append(self.expr())
            if not self.accept(","): break
        self.take("}")
        if len(parts) == 1 and not isinstance(parts[0], Bits): return parts[0]
        out, width = 0, 0
        for p in parts:
            w = p.width if isinstance(p, Bits) else self.part_width
            out, width = out << w | int(p) & ((1 << w) - 1), width + w
        b = Bits(out, width); b.cat = True
        return b
    part_width = 16                                                     # `lane >> n` inside a store's braces

    # -- statements
    def run(self, statements):
        active = True
        branch_taken = False
        for s in statements:
            if not s: active = True; branch_taken = False; continue
            self.toks, self.i = tokens(s), 0
            if not self.toks: continue
            t = self.peek()
            chained = t == ("id", "else")
            if chained: self.i += 1; t = self.peek()
            if t == ("id", "if"):
                self.i += 1
                cond = bool(self.expr()); self.take(":")
                active = cond and not (chained and branch_taken)
                branch_taken = branch_taken and chained or active
                if self.peek()[0] == "end": continue
                if active: self.statement()
                continue
            if active: self.statement()
    def statement(self):
        # `value => store128(address)`
        depth_arrow = next((k for k, t in enumerate(self.toks) if t == ("op", "=>")), None)
        if depth_arrow is not None:
            v = self.expr(); self.take("=>")
            n = int(self.take()[5:]) // 8
            self.take("("); a = self.expr(); self.take(")")
            return self.new.store(int(a) & 0xffffffff, n, int(v))
        if self.peek() == ("id", "MEM"):
            self.i += 1; self.take("("); a = self.expr(); self.take(")"); self.take("=")
            v = self.expr()
            return self.new.store(int(a) & 0xffffffff, v.width // 8, int(v))
        targets = [self.target()] if not self.accept("{") else self.targets()
        self.take("=")
        if len(targets) == 1 and self.peek()[0] == "id" and re.fullmatch(r"store\d+", self.peek()[1]):    # `qu = store128(a)`
            n = int(self.take()[5:]) // 8
            self.take("("); a = self.expr(); self.take(")")
            return self.new.store(int(a) & 0xffffffff, n, self.raw(targets[0][0])[0])
        v = int(self.expr())
        if self.lane_sat and len(targets) == 1 and targets[0][1] is not None and targets[0][1] - targets[0][2] < 32 and (self.where(targets[0][0])[1] == "q" or targets[0][0] == "temp"):
            # these write a wider result to a lane: with sat it is saturated, else its low bits
            # (Table 4.7-1, and binutils' names for the field's values, trunc and sat)
            w = targets[0][1] - targets[0][2] + 1
            v = self.clamp(v, -(1 << w - 1) if self.signed else 0, (1 << w - self.signed) - 1)
        if self.peek()[0] != "end": raise SyntaxError(f"left over: {self.toks[self.i:]}")
        for name, hi, lo in reversed(targets):
            w = (hi - lo + 1) if hi is not None else 128
            self.write(name, hi, lo, v if len(targets) == 1 else v & ((1 << w) - 1))
            v >>= w if len(targets) > 1 else 0
    def target(self):
        name = self.take()
        if not self.accept("["): return name, None, None
        hi = int(self.expr()); lo = int(self.expr()) if self.accept(":") else hi
        self.take("]")
        return name, hi, lo
    def targets(self):
        out = [self.target()]
        while self.accept(","): out.append(self.target())
        self.take("}")
        return out

# ---------------------------------------------------------------- ellipses

def expand(statements):
    """Write out the lines a `...` stands for: the numbers go on from the line before to the line
    after, a lane at a time; without a line after, on from the two lines before to the last lane.
    A `...` between terms likewise."""
    out = []
    statements = [re.sub(r"\s+", " ", s).replace("…", "...").strip() for s in statements]
    for k, s in enumerate(statements):
        if s != "...": out.append(inline_ellipsis(s)); continue
        b = [x for x in out if x][-1]
        after = statements[k + 1] if k + 1 < len(statements) else ""
        cur = [n for n, _, _ in positions(b)]
        if shape(after) == shape(b):
            last = [n for n, _, _ in positions(after)]
            count = lines_between(b, after)
            step = [(y - x) // count for x, y in zip(cur, last)]
        else:
            step = [y - x for (x, _, _), y in zip(positions([x for x in out if x][-2]), cur)]
            count = (127 - cur[0]) // step[0] + 1
        for _ in range(1, count):
            cur = [c + d for c, d in zip(cur, step)]
            out.append(fill(b, positions(b), cur))
    return out

def lines_between(b, after):
    """How many lanes on `after` is from `b`: every slice moves by its own width a lane, every
    number in a name by one."""
    slices = lambda t: [(int(h), int(l)) for h, l in re.findall(r"\[ ?(\d+) ?: ?(\d+) ?\]", t)]
    names = lambda t: [int(n) for n in re.findall(r"(?<=[a-z])\d+(?=\[)", t)]
    counts = {(h2 - h) // (h - l + 1) for (h, l), (h2, _) in zip(slices(b), slices(after)) if h2 != h} | {y - x for x, y in zip(names(b), names(after)) if x != y}
    if len(counts) != 1: raise SyntaxError((b, after))
    return counts.pop()

NUM = re.compile(r"(?<=[\[: ])\d+(?=[ :\]])|(?<=[a-z])\d+(?=\[)")
def mask(t): return NUM.sub("#", t)
def shape(t): return re.sub(r"\s", "", re.sub(r"(add|temp|temp_shf)(?=#)", r"\1", mask(t)))
def positions(t): return [(int(m.group()), m.start(), m.end()) for m in NUM.finditer(t)]
def fill(t, pos, vals):
    out, last = "", 0
    for (_, s, e), v in zip(pos, vals): out += t[last:s] + str(v); last = e
    return out + t[last:]
def inline_ellipsis(s):
    m = re.search(r"\+ \.\.\. \+", s)
    if not m: return s
    head, tail = s[:m.start()].rstrip(), s[m.end():].strip()
    terms = split_terms(head)
    a, b = terms[-2], terms[-1]
    pa, pb, pn = positions(a), positions(b), positions(tail)
    cur, out = [x[0] for x in pb], head
    step = [y[0] - x[0] for x, y in zip(pa, pb)]
    while True:
        cur = [c + d for c, d in zip(cur, step)]
        out += " + " + fill(b, pb, cur)
        if cur == [x[0] for x in pn]: return out
        assert cur[0] < 256, s
def split_terms(s): return [t.strip() for t in re.split(r"\+|(?<==)", s) if t.strip()]

# ---------------------------------------------------------------- the state, the same as the test's

M64 = (1 << 64) - 1
class Rng:
    def __init__(self, seed): self.s = seed
    def next(self):                                                     # splitmix64
        self.s = (self.s + 0x9e3779b97f4a7c15) & M64
        z = self.s
        z = ((z ^ z >> 30) * 0xbf58476d1ce4e5b9) & M64
        z = ((z ^ z >> 27) * 0x94d049bb133111eb) & M64
        return z ^ z >> 31

RAM, RAM_LEN = 0x4ff60000, 512
class State:
    chip = "p4"
    f = ()
    def copy(self):
        c = State(); c.chip, c.q, c.x, c.f, c.s, c.mem = self.chip, self.q[:], self.x[:], self.f[:], dict(self.s), self.mem[:]
        return c
    @staticmethod
    def random(seed, pointer, chip="p4"):
        """`pointer`: the general register that addresses memory (0: none)."""
        r, st = Rng(seed), State()
        st.chip = chip
        def lanes():
            k, v = r.next() % 6, r.next() | r.next() << 64
            if k == 0: return sum([0x80, 0x7f, 0xff, 0, 1, 0x81, 0x7e, 0xfe][v >> 4 * i & 7] << 8 * i for i in range(16))
            if k == 1: return sum([0x8000, 0x7fff, 0xffff, 0, 1, 0x8001, 0x7ffe, 0xfffe][v >> 4 * i & 7] << 16 * i for i in range(8))
            if k == 2: return sum([0x80000000, 0x7fffffff, 0xffffffff, 0, 1, 0x80000001, 0x7ffffffe, 0xfffffffe][v >> 4 * i & 7] << 32 * i for i in range(4))
            if k == 3: return sum((((v >> 6 * i & 63) - 32) & 0xffff) << 16 * i for i in range(8))
            return v
        st.q = [lanes() for _ in range(8)]
        n = 32 if chip == "p4" else 16
        st.x = [0] + [r.next() & 0xffffffff if r.next() & 1 else r.next() & 63 for _ in range(n - 1)]
        acc = "XACC" if chip == "p4" else "ACCX"
        wide = 256 if chip == "p4" else 160
        st.s = {"QACC_L": (lanes() | lanes() << 128) & (1 << wide) - 1, "QACC_H": (lanes() | lanes() << 128) & (1 << wide) - 1, acc: r.next() & (1 << 40) - 1,
                "SAR": r.next() & 63, "SAR_BYTE": r.next() & 15, "FFT_BIT_WIDTH": 3 + r.next() % 8, "UA_STATE": lanes()}
        if r.next() & 1: st.s[acc] = [0x7fffffffff, 0x8000000000, 0xffffffffff, 0][r.next() & 3]
        if chip == "p4": st.s["CFG"] = 0
        else: st.f = [r.next() & 0xffffffff for _ in range(16)]; st.s["GPIO_OUT"] = r.next() & 255; st.s["GPIO_IN"] = 0
        st.mem = [r.next() & 0xff for _ in range(RAM_LEN)]
        if pointer: st.x[pointer] = RAM + 192 + r.next() % 64
        return st
    # P4 TRM 4.4.3.1, S3 TRM 1.5.3: addresses are aligned by clearing their low bits
    def load(self, a, n): a &= -n; return int.from_bytes(bytes(self.mem[a - RAM:a - RAM + n]), "little")
    def store(self, a, n, v): a &= -n; self.mem[a - RAM:a - RAM + n] = list((v & (1 << 8 * n) - 1).to_bytes(n, "little"))
    def digest(self):
        out = bytearray()
        for q in self.q: out += q.to_bytes(16, "little")
        for x in self.x: out += x.to_bytes(4, "little")
        for f in self.f: out += f.to_bytes(4, "little")
        order = (("QACC_L", 32), ("QACC_H", 32), ("XACC", 5), ("SAR", 1), ("SAR_BYTE", 1), ("FFT_BIT_WIDTH", 1), ("UA_STATE", 16), ("CFG", 4)) if self.chip == "p4" else \
            (("QACC_L", 20), ("QACC_H", 20), ("ACCX", 5), ("SAR", 1), ("SAR_BYTE", 1), ("FFT_BIT_WIDTH", 1), ("UA_STATE", 16), ("GPIO_OUT", 1))
        for k, n in order: out += int(self.s[k]).to_bytes(n, "little")
        out += bytes(self.mem)
        if os.environ.get("PIE_TRM_STATE"): return out.hex()
        h = 0xcbf29ce484222325
        for b in out: h = (h ^ b) * 0x100000001b3 & M64
        return f"{h:016x}"

# ---------------------------------------------------------------- the opcode table

def table_s3():
    """[(name, value, mask, length, [(role, pieces, signed, scale)])] of the Xtensa crate's pie_table.rs."""
    out = []
    for n, l, m, v, f in re.findall(r'name: "([^"]+)", len: (\d), mask: (0x\w+), value: (0x\w+), fields: &\[(.*?)\], kind', open(TABLE["s3"]).read()):
        fields = [(r.lower(), [tuple(map(int, x)) for x in re.findall(r"\((\d+), (\d+), (\d+)\)", p)], s == "true", int(k))
                  for r, p, s, k in re.findall(r"role: Role::(\w+), pieces: &\[(.*?)\], signed: (\w+), scale: (\d+)", f)]
        out.append((n, int(v, 16), int(m, 16), int(l), fields))
    return out

def operands_s3(fields, word):
    out = {}
    for role, pieces, signed, scale in fields:
        v = sum((word >> at & (1 << hi - lo + 1) - 1) << lo for hi, lo, at in pieces)
        width = max(hi for hi, _, _ in pieces) + 1
        if signed and v >> width - 1: v -= 1 << width
        if role[0] == "q": out[role] = ("q", v)
        elif role[0] == "a": out[role] = ("x", v)
        elif role[0] == "f": out[role] = ("f", v)
        elif role == "imm": out["imm"] = ("i", v * scale)
        elif role == "upd": out["upd4"] = ("i", v)
        elif role == "sar": out.update({k: ("i", v) for k in ("sar2", "sar4", "sar16")})
        # ldxq and stxq have two selectors, of the word and of the index
        elif "sel4" in out: out["sel8"] = ("i", v)
        else: out.update({k: ("i", v) for k in ("sel2", "sel4", "sel16")}); out["sel"] = ("i", v)
    if "sel" in out: out.setdefault("sel8", out["sel"])
    return out

def table(name):
    """[(name, match, mask, [(kind, field)])] of one table of the P4's pie_table.rs, the general row last."""
    t = open(TABLE["p4"]).read()
    body = t[t.index(f"static {name}:"):]
    body = body[:body.index("\n];")]
    rows = re.findall(r'name: "([^"]+)", match_: (0x\w+), mask: (0x\w+), args: &\[(.*?)\] \}', body)
    return [(n, int(m, 16), int(k, 16), re.findall(r"Arg::(\w+)\((\w+)\)", a)) for n, m, k, a in rows]

def field(f, word):
    """An operand field by the name piegen.py gives it: pieces `<lsb>x<width>s<shift>`, then
    `s<bits>` for a signed value and `x<scale>`."""
    v = 0
    for lsb, width, shift in re.findall(r"(\d+)x(\d+)s(\d+)", f): v |= (word >> int(lsb) & (1 << int(width)) - 1) << int(shift)
    m = re.search(r"_s(\d+)(?:_|$)", f)
    if m and v >> int(m.group(1)) - 1 & 1: v -= 1 << int(m.group(1))
    m = re.search(r"_x(\d+)$", f)
    return v * int(m.group(1)) if m else v

# ---------------------------------------------------------------- what the TRM leaves open or misprints

def fix_s3(name, ops):
    """The ESP32-S3's, likewise. Its registers have other names than the P4's."""
    if name == "ee.bitrev":
        out = [f"temp{k}[15:0] = as[15:0] + {k}" for k in range(8)]
        for w in range(3, 11):
            out += [f"if FFT_BIT_WIDTH=={w}:"] + [f"qa[{16 * k + 15}:{16 * k}] = {{{16 - w}'h0, max(temp{k}[{w - 1}:0], Switch{w}(temp{k}[{w - 1}:0]))}}" for k in range(6 if w == 3 else 8)]
            if w == 3: out.append("qa[127:96] = 0")
        return out + ["", "as[31:0] = as[31:0] + 8"]
    text = "\n".join(ops)
    text = re.sub(r"\bad\[31:0\]d", "add", text)                                  # "add" with the text of ad's field put in
    text = re.sub(r"add ?\n?(\d+)\[", r"add\1[", text)
    text = re.sub(r"\{\d*\{?[^{}]*(?:\{0\})?[^{}]*\}?,? ?imm\w*\[[^\]]*\](?:, ?\d*\{?0\}?)?\}", "imm", re.sub(r"\{\d+\{imm\w*\[\d+\]\}, ?", "{", text))    # the immediate, sign-extended and scaled
    text = re.sub(r"as \+= imm\w*", "as[31:0] = as[31:0] + imm", text)
    text = re.sub(r"\bimm\d+\b", "imm", text)
    text = text.replace("ACCX[40:0]", "ACCX[39:0]").replace("[128: 96]", "[127: 96]")
    if name in ("ee.ldxq.32", "ee.stxq.32"): text = text.replace("qs[ 63: 47]", "qs[ 63: 48]")
    # the vector shifts use the lower five bits of SAR (section 1.5.2.1, against the six here)
    if re.match(r"ee\.vs[lr]\.32", name): text = text.replace("SAR[5:0]", "SAR[4:0]")
    text = text.replace("0x{}", "0x").replace("2^{w0}", "2^{20}").replace("imm256[7:0]", "imm")
    text = re.sub(r" *1\.8\.\d+ MV\.QR.*", "", text, flags=re.S)
    m = re.fullmatch(r"ee\.(ldqa|mov)\.([su])(8|16)\.(128\.[ix]p|qacc)", name)
    if m:
        # some forms elide all the lanes between the first and the last, one repeats a sign bit's
        # number: the lanes in order, then
        w = int(m[3]); a, n = w * 5 // 2, 64 // w
        src = "dataIn" if m[1] == "ldqa" else "qs"
        lane = lambda k: f"QACC_{'LH'[k // n]}[{a * (k % n) + a - 1}:{a * (k % n)}] = {{{a - w}{{{f'{src}[{w * k + w - 1}]' if m[2] == 's' else 0}}}, {src}[{w * k + w - 1}:{w * k}]}}"
        lanes = "\n".join(map(lane, range(2 * n)))
        text = lanes if m[1] == "mov" else "dataIn[127:0] = load128({as[31:4],4{0}})\n" + lanes + "\n" + text.split("\n")[-1]
    # two forms leave out the last step of the others, which the description has ("saturated and then stored in ACCX")
    if name.startswith("ee.vmulas.s8.accx") and "min(" not in text: text = re.sub(r"\n\n", "\nACCX[39:0] = min(max(sum[40:0], -2^{39}), 2^{39}-1)\n\n", text, count=1)
    # the inner sums of the butterflies are of 16 bits, as the outer ones say of theirs (Espressif's
    # emulator, which its release notes say matches the chip in every ee.* instruction)
    if name.startswith("ee.fft.ams."): text = re.sub(r"\((q[xy] ?\[[^\]]*\] [-+] q[xy] ?\[[^\]]*\])\) \*", r"wrap16(\1) *", text)
    if name == "ee.fft.r2bf.s16.st.incp": text = re.sub(r"\((qx\[[^\]]*\] \+ qy\[[^\]]*\])\) >>", r"wrap16(\1) >>", text)
    out, open_ = [], False
    for o in text.split("\n"):
        if open_: out[-1] += " " + o
        else: out.append(o)
        open_ = out[-1].count("{") > out[-1].count("}")
    return out

def fix(name, ops):
    """The statements with the TRM's misprints corrected, each with its reason."""
    if not name.startswith("esp."): return fix_s3(name, ops)
    if name == "esp.fft.bitrev":
        # the widths between 4 and 10 are elided, `tmp` is `temp`
        out = [f"temp{k}[15:0] = rs1[15:0] + {k}" for k in range(8)]
        for w in range(3, 11):
            # (of width 3 the text clears the last two lanes; Espressif's emulator, which its
            # release notes say matches the chip, fills them like the others)
            out += [f"if FFT_BIT_WIDTH=={w}:"] + [f"qv[{16 * k + 15}:{16 * k}] = {{{16 - w}'h0, max(temp{k}[{w - 1}:0], Switch{w}(temp{k}[{w - 1}:0]))}}" for k in range(8)]
        return out + ["", "rs1[31:0] = rs1[31:0] + 8"]
    if name.startswith("esp.vzipt.8"):
        # temp1 and temp2 are printed with 16-bit lanes for 8-bit data: the lanes go on in order, as temp0's
        n = {}
        def lane(m): k = n.get(m[1], 0); n[m[1]] = k + 1; return f"{m[1]}[{8 * k + 7}:{8 * k}] ="
        return [re.sub(r"^(temp\d)\[[^\]]*\] =", lane, o) if "temp" in o and o.startswith("temp") else o for o in ops]
    text = "\n".join(ops)
    text = text.replace("load128(as[", "load128(rs1[").replace("maxt_", "max_t")
    # `signed4(imm4)` is the sign-extended immediate the table already gives
    text = re.sub(r"signed\d+\(imm\d+\)", "imm", text)
    text = re.sub(r"\bimm(4|8|16)\b", "imm", text)
    if name in ("esp.ldxq.32", "esp.stxq.32"): text = text.replace("qw[ 63: 47]", "qw[ 63: 48]")          # eight 16-bit indices
    if name.startswith("esp.srcmb."): text = re.sub(r"(qu\[ 71: 64\] = min\((?:max\()?)DATA_L\[", r"\1DATA_H[", text)     # lane 8 is QACC_H's first
    if re.match(r"esp\.cmul\.[su]8", name): text = text.replace("qx[ 31: 16]", "qx[ 31: 24]")                            # 8-bit lanes
    if name == "esp.fft.ams.s16.st.incp": text = re.sub(r"\bqv\[", "qu[", text).replace("store128(rs2[31:0])", "store128(rs1[31:0])").replace("store128(rs 2[31:0])", "store128(rs1[31:0])")   # its operands are qu and rs1
    # these two take the low bits where the other two saturate; Espressif's emulator saturates in all four
    if name in ("esp.fft.ams.s16.st.incp", "esp.fft.ams.s16.ld.r32.decp"):
        text = re.sub(r"temp([0-3])\[15:0\]", r"temp\1[33:0]", text)
        text = text.replace("temp4[16:0] = temp1[33:0] + temp3[33:0]", "temp4[15:0] = sat_s16(temp1[33:0] + temp3[33:0])").replace("temp5[16:0] = temp0[33:0] + temp2[33:0]", "temp5[15:0] = sat_s16(temp0[33:0] + temp2[33:0])")
    if name == "esp.fft.ams.s16.ld.r32.decp": text = text.replace("+ qy[ 79: 64]", "+ qw[ 79: 64]").replace("- qy[ 95: 80]", "- qw[ 95: 80]")      # the butterfly of the other three
    if name in ("esp.srcmb.u16.qacc", "esp.srcmb.u8.qacc", "esp.srcmb.s16.qacc"):
        # without saturation the low bits of the shifted value, as in the signed forms' DATA
        head, tail = text.split("if sel2 == 0:", 1)
        text = head + "if sel2 == 0:" + re.sub(r"= temp(\d+)\[", r"= temp_shf\1[", tail)
    if name in ("esp.mov.u16.qacc", "esp.mov.s16.qacc", "esp.ldqa.s16.128.ip", "esp.ldqa.s16.128.xp", "esp.ldqa.u16.128.ip", "esp.ldqa.u16.128.xp"):
        # QACC_H printed with the ESP32-S3's 40-bit lanes: 64 bits here (section 4.3.4.1)
        for k in range(4): text = re.sub(r"QACC_H\[ ?%d ?: ?%d ?\]" % (40 * k + 39, 40 * k), f"QACC_H[{64 * k + 63}:{64 * k}]", text)
        text = text.replace("QACC_H[159:192]", "QACC_H[255:192]")
    text = text.replace("QACC_L[128: 96]", "QACC_L[127: 96]").replace("qz[ 79: 71]", "qz[ 79: 72]")
    # the vector shifts use the lower five bits of SAR (section 4.4.1.3.1), and so do the 8-bit
    # products, of which the text says it for ESP.VMUL.S8 only (Espressif's emulator for all)
    if re.match(r"esp\.(vs[lr]\.[su]32|vmul\.u8(\.|$)|cmul\.[su]8)", name): text = re.sub(r"SAR\[5 ?: ?0\]", "SAR[4:0]", text)
    # flags and the reserved bits of CFG are not written
    if name == "esp.movx.w.cfg": text = "CFG[8:0] = rs1[8:0] & 0x1f3"
    if name == "esp.vmul.s32.s16xs16": text = text.replace("qz[ 63: 0]", "qz[ 63: 32]")
    # shifted first ("addx2")
    if re.match(r"esp\.(add|sub)x", name): text = re.sub(r"rs2<<(\d)", r"(rs2<<\1)", text)
    # the lanes it reads are 2 and 3, as the other three write the pair they read
    if name == "esp.fft.ams.s16.ld.incp": text = re.sub(r"q([zv])\[15:0\]", r"q\1[47:32]", text); text = re.sub(r"q([zv])\[31:16\]", r"q\1[63:48]", text)
    # the unsigned accumulators are bounded by their unsigned maximum in the .LDBC forms and in the descriptions
    if re.match(r"esp\.vmulas\.u\d+\.qacc", name): text = text.replace("2^63-1", "2^{64}-1").replace("2^31-1", "2^{32}-1")
    # complex products: the imaginary part is a sum in the first pair of some forms and by definition
    if name.startswith("esp.vcmulas."): text = re.sub(r"^(add_[1357]\[.*)\*(q[xy]\s*\[[^\]]*\]) - ", r"\1*\2 + ", text, flags=re.M)
    if name == "esp.vldext.s8.xp": text = re.sub(r"\bqv\[", "qz[", text)                                    # its operand is qz
    # the products of eight bits take five bits of SAR in the widening form too (Espressif's emulator)
    if name == "esp.vmul.s16.s8xs8": text = text.replace("SAR[5:0]", "SAR[4:0]")
    # the first source is the data and the second the factors, as esp-dl uses it (dl_esp32p4_prelu.S:
    # `esp.vprelu.s8 output, input, alpha, shift`) and as on the ESP32-S3; the names here are exchanged
    if name.startswith("esp.vprelu."): text = text.replace("qx", "q#").replace("qy", "qx").replace("q#", "qy")
    if name.startswith("esp.vabs."): text = re.sub(r"qv(\[[^\]]*\]).*", r"qv\1 = (qy\1 < 0) ? -qy\1 : qy\1", text)    # .16 mixes in 8-bit lanes
    if name.startswith("esp.vmulas.u"): text = text.replace("XACC[40:0]", "XACC[39:0]")
    if name.startswith("esp.vsat."):
        # printed with min and max exchanged, which would give the upper bound for every lane; ESP.SAT has them right
        text = re.sub(r"min_t(.*)= max\( (rs[^)]*)\)", r"min_t\1= min( \2)", text)
        text = re.sub(r"max_t(\S*) = min\( (rs[^)]*)\)", r"max_t\1 = max( \2)", text)
        text = text.replace(";0]", ":0]")
    if re.match(r"esp\.v(s?sub)s?\.u", name):
        # "the results are saturated": an unsigned lane below zero to zero, which min() alone leaves out
        text = re.sub(r"min\( ?(q\S*(?: ?\d+: ?\d+\])? - \S+(?: ?\d+: ?\d+\])?), (2\^\{\d+\}-1) ?\)", r"min(max(\1, 0), \2)", text.replace("\uffff", "-").replace("\ufffe", "-"))
    if name == "esp.movi.8.q": text = text.replace("sel == 2: qy[31 : 0] = { qy[31 : 0]", "sel == 2: qy[31 : 0] = { qy[31 : 24]").replace("sel == 3: qy[31 : 24]", "sel == 3: qy[31 : 0]")
    # a store whose braces span lines is one statement
    out, open_ = [], False
    for o in text.split("\n"):
        if open_: out[-1] += " " + o
        else: out.append(o)
        open_ = out[-1].count("{") > out[-1].count("}")
    return out

# PERF counts events of the pipeline, which nothing models
LEFT_OUT = {"esp.movx.r.perf", "esp.movx.w.perf"}

def signedness(name): return name not in ("esp.fft.bitrev", "ee.bitrev") and not re.search(r"\.u(8|16|32)?(\.|$)", name)

def operands_of(name, syntax, args, word):
    names = syntax.split(" ", 1)[1].split(",") if " " in syntax else []
    names = [n.strip() for n in names]
    if len(names) != len(args): raise SyntaxError(f"{name}: {names} against {args}")
    out, sat, rm = {}, 1, 7
    for n, (kind, f) in zip(names, args):
        v = field(f, word)
        if kind == "Q": out[n] = ("q", v)
        elif kind == "X": out[n] = ("x", v | 8)
        elif kind == "R": out[n] = ("x", v)                              # (main() keeps to the registers above)
        elif kind == "Sat": sat = v
        elif kind == "Rm": rm = v
        else:
            out[n] = ("i", v)
            if n.startswith("imm"): out["imm"] = ("i", v)
    out.setdefault("sel2", ("i", sat))                                  # ESP.SRCMB.*: xespv2p1's name of sat
    return out, sat, rm

def written_q(operands, statements):
    """The Q operands the statements write."""
    return [n for n, (k, _) in operands.items() if k == "q" and any(re.match(r"\{?.*\b%s\b[^=]*=(?!=|>)" % n, s) for s in statements)]

def seed_of(name): return Rng(int.from_bytes(name.encode()[-8:], "little"))

def main_s3(path):
    trm, lines, failed = instructions(path, "s3"), [], 0
    for name, value, mask, length, fields in table_s3():
        if name == "mv.qr": continue                                      # no pseudocode
        syntax, ops = trm[name]
        rng = seed_of(name)
        try:
            statements = expand(fix(name, ops))
            memory = any(re.search(r"load\d|store\d", s) for s in statements)
            done = 0
            while done < CASES:
                word = rng.next() & (0xffffffff if length == 4 else 0xffffff) & ~mask | value
                operands = operands_s3(fields, word)
                q = written_q(operands, statements)
                regs = [v for k, v in operands.values() if k == "x"]
                if len({operands[n][1] for n in q}) < len(q) or any(v < 4 for v in regs): continue
                written = [operands[n][1] for n in ("as", "at", "au") if n in operands]
                if len(set(written)) < len(written): continue
                loaded = [operands[k][1] for k in operands if k.startswith("fu")]
                if len(set(loaded)) < len(loaded): continue
                sel, upd = operands.get("sel8", (0, 0))[1], operands.get("upd4", (0, 0))[1]
                # selectors the text defines nothing for
                if name.startswith(("ee.srcmb", "ee.srs")) and sel or name == "ee.fft.cmul.s16.ld.xp" and sel > 5 or name == "ee.fft.cmul.s16.st.xp" and (sel < 6 or upd > 2): continue
                ptr = operands["as"][1] if memory else 0
                seed = rng.next()
                st = State.random(seed, ptr, "s3")
                if name in ("ld.qr", "st.qr"): st.x[ptr] = st.x[ptr] - operands["imm"][1]
                if "xq.32" in name: st.q = [q & sum(15 << 16 * i for i in range(8)) for q in st.q]
                m = Machine(st, operands, signedness(name), 0, 1)
                m.shift_lanes = False
                m.x_signed = name.startswith("ee.fft.ams")
                m.run(statements)
                lines.append(f"{name} {word:08x} {ptr} {seed:016x} {m.new.digest()}")
                done += 1
        except Exception as e:
            failed += 1
            print(f"{name}: {type(e).__name__} {e}", file=sys.stderr)
            if os.environ.get("TRACE"): raise
    print(f"# scripts/pietrm.py s3: {CASES} cases each", *lines, sep="\n")
    if failed: sys.exit(f"{failed} instructions failed")

def main():
    if len(sys.argv) != 3 or sys.argv[1] not in ("p4", "s3"): sys.exit(__doc__)
    if sys.argv[1] == "s3": return main_s3(sys.argv[2])
    trm = instructions(sys.argv[2])
    rows = {}
    for n, m, k, a in table("TABLE_2P2"):
        if n not in LEFT_OUT: rows[n] = (m, k, a)            # the last row of a name is the general one
    failed, lines = 0, []
    for name, (match, mask, args) in rows.items():
        syntax, ops = trm[name]
        rng = seed_of(name)
        try:
            statements = expand(fix(name, ops))
            memory = any(re.search(r"load\d|store\d|MEM\(", s) for s in statements)
            done = 0
            fields = [f for k, f in args if k in ("Sat", "Rm")]
            while done < CASES + (EXPLICIT if fields else 0):
                word = rng.next() & 0xffffffff & ~mask | match
                operands, sat, rm = operands_of(name, syntax, args, word)
                # first the forms with the assembler's defaults, then any
                if done < CASES and (sat, rm) != (1, 7): continue
                written = written_q(operands, statements)
                if len({operands[n][1] for n in written}) < len(written): continue      # two results, one register: illegal
                if any(k == "x" and not v & 8 for k, v in operands.values()): continue
                ptr = operands.get("rs1", (None, 0))[1] if memory else 0
                # selectors the text defines nothing for
                sel, upd = operands.get("sel8", (0, 0))[1], operands.get("upd4", (0, 0))[1]
                if re.match(r"esp\.(movi\.16|vsmulas\.[su]16)\.", name) and operands["sel16"][1] > 7: continue                 # eight lanes
                if name == "esp.fft.cmul.s16.ld.xp" and sel > 5 or name == "esp.fft.cmul.s16.st.xp" and (sel < 6 or upd > 2): continue
                if name == "esp.fft.ams.s16.st.incp" and operands["rs1"] == operands["rs2"]: continue
                seed = rng.next()
                st = State.random(seed, ptr)
                # CFG.vxrm: 0, its value after reset, or any
                cfg = st.s["CFG"] = (rng.next() % 8 if rng.next() & 1 else 0) << 4
                if "xq.32" in name: st.q = [q & sum(15 << 16 * i for i in range(8)) for q in st.q]         # indices into the memory there is
                m = Machine(st, operands, signedness(name), rm if rm != 7 else cfg >> 4, sat)
                m.lane_sat = bool(re.match(r"esp\.(vmul|cmul|vp?relu|vs[lr]d|vsl|fft)\.", name))
                m.shift_lanes = name.startswith("esp.srcmb") and ".q.qacc" in name
                m.x_signed = name == "esp.sat" or name.startswith(("esp.vsat.s32", "esp.fft.ams"))
                m.run(statements)
                # the sticky flags: vxsat for the instructions with a sat field (not for XACC's
                # bounds: Espressif's emulator), rm_exc where dynamic rounding finds no mode
                if m.saturated and any(k == "Sat" for k, _ in args) and not re.match(r"esp\.vmulas.*\.xacc", name): m.new.s["CFG"] |= 4
                if m.inexact and rm == 7 and cfg >> 4 == 7: m.new.s["CFG"] |= 8
                lines.append(f"{name} {word:08x} {ptr} {cfg} {seed:016x} {m.new.digest()}")
                done += 1
        except Exception as e:
            failed += 1
            print(f"{name}: {type(e).__name__} {e}", file=sys.stderr)
            if os.environ.get("TRACE"): raise
    print(f"# scripts/pietrm.py p4: {len(rows)} instructions, {CASES} cases each, {EXPLICIT} with sat and rm fields", *lines, sep="\n")
    if failed: sys.exit(f"{failed} instructions failed")

if __name__ == "__main__": main()
