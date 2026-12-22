#!/usr/bin/env python3
"""What a Linux host's TCP answers a guest, for the relay's (crates/world/src/net/tcp.rs).

    python3 scripts/net-oracle/tcp.py                  # run every scenario again, write the transcripts
    python3 scripts/net-oracle/tcp.py overlap resets   # these

Each scenario below plays a guest's segments at a server on the running kernel, in a container
without network, over a TUN interface, and writes what the kernel answered and when to
crates/world/tests/tcp/<name>.txt. `cargo test -p world kernel` plays the same input at the relay
and compares. Lines of a transcript, times in ms since the scenario began:

    T > FLAGS seq=S ack=A win=W len=L [mss=M]   the guest sends (S from its first SYN, A from the server's)
    T app send N | close | gone                 the server writes, closes; there is no server at all
    T < FLAGS seq=S ack=A len=L [win=0]         the kernel sends (its window only when it is shut)
    T end

The kernel runs Reno without SACK, timestamps and window scaling (the guest offers none, as
ESP-IDF's lwIP by default) and without rate limits on its ACKs to bad segments.
"""
import os
import pathlib
import socket
import struct
import subprocess
import sys
import threading
import time

ROOT = pathlib.Path(__file__).resolve().parent.parent.parent
OUT = ROOT / "crates/world/tests/tcp"
IMAGE = "m5emu-net-oracle:local"
GUEST, SERVER, PORT = "10.0.2.15", "10.0.2.101", 80
FLAGS = {"F": 1, "S": 2, "R": 4, "P": 8, "A": 16}

HANDSHAKE = ["> S seq=0 win=5760 mss=1440", "wait 20", "> A seq=1 ack=1 win=5760", "wait 20"]
QUICK = [line for i in range(17) for line in (f"> A seq={1 + 100 * i} ack=1 win=5760 len=100", "wait 5")]
SCENARIOS = {
    "data": HANDSHAKE + ["> PA seq=1 ack=1 win=5760 len=100", "wait 50", "app send 200", "wait 20", "> A seq=101 ack=201 win=5560", "wait 100"],
    "overlap": HANDSHAKE + ["> A seq=1 ack=1 win=5760 len=100", "wait 20", "> A seq=51 ack=1 win=5760 len=100", "wait 20", "> A seq=1 ack=1 win=5760 len=150", "wait 20",
                            "> A seq=1 ack=1 win=5760 len=400", "wait 20", "> A seq=301 ack=1 win=5760 len=100", "wait 100"],
    "early": HANDSHAKE + ["> A seq=101 ack=1 win=5760 len=100", "wait 20", "> A seq=301 ack=1 win=5760 len=100", "wait 20", "> A seq=151 ack=1 win=5760 len=100", "wait 20",
                          "> A seq=1 ack=1 win=5760 len=100", "wait 20", "> A seq=251 ack=1 win=5760 len=50", "wait 20", "> FA seq=501 ack=1 win=5760", "wait 20",
                          "> A seq=401 ack=1 win=5760 len=100", "wait 50"],
    "keepalive": HANDSHAKE + ["> A seq=1 ack=1 win=5760 len=10", "wait 100", "> A seq=10 ack=1 win=5760", "wait 20", "> A seq=10 ack=1 win=5760 len=1", "wait 100"],
    "retransmission": HANDSHAKE + ["app send 3000", "wait 7000", "> A seq=1 ack=1441 win=5760", "wait 3000", "> A seq=1 ack=3001 win=5760", "wait 300", "app send 10", "wait 700"],
    "syn-ack": ["> S seq=0 win=5760 mss=1440", "wait 500", "> S seq=0 win=5760 mss=1440", "wait 8000", "> A seq=1 ack=1 win=5760", "wait 100"],
    "shut-window": HANDSHAKE + ["app send 10000", "wait 20", "> A seq=1 ack=5761 win=0", "wait 3500", "> A seq=1 ack=5761 win=2880", "wait 50", "> A seq=1 ack=8641 win=5760", "wait 50",
                                "> A seq=1 ack=10001 win=5760", "wait 50"],
    "loss": ["> S seq=0 win=60000 mss=1000", "wait 20", "> A seq=1 ack=1 win=60000", "wait 20", "app send 10000", "wait 20", "> A seq=1 ack=1001 win=60000", "wait 5"]
            + ["> A seq=1 ack=1001 win=60000", "wait 2"] * 5 + ["wait 10", "> A seq=1 ack=4001 win=60000", "wait 20", "> A seq=1 ack=10001 win=60000", "wait 100"],
    "slow-start": ["> S seq=0 win=60000 mss=1000", "wait 20", "> A seq=1 ack=1 win=60000", "wait 20", "app send 60000", "wait 50", "> A seq=1 ack=2001 win=60000", "wait 20", "> A seq=1 ack=10001 win=60000", "wait 20",
                   "> A seq=1 ack=30001 win=60000", "wait 20"],
    "guest-closes": HANDSHAKE + ["> PFA seq=1 ack=1 win=5760 len=50", "wait 50", "app send 100", "wait 20", "> A seq=52 ack=101 win=5760", "wait 20", "app close", "wait 20",
                                 "> A seq=52 ack=102 win=5760", "wait 50", "> S seq=1000000 win=5760 mss=1440", "wait 50"],
    "server-closes": HANDSHAKE + ["app close", "wait 20", "> A seq=1 ack=2 win=5760", "wait 20", "> FA seq=1 ack=2 win=5760", "wait 20", "> FA seq=1 ack=2 win=5760", "wait 20",
                                  "> S seq=4294000000 win=5760 mss=1440", "wait 20", "> S seq=70000 win=5760 mss=1440", "wait 50"],
    "resets": HANDSHAKE + ["> R seq=100 win=5760", "wait 20", "> R seq=4294900000 win=5760", "wait 20", "> R seq=1 win=5760", "wait 20", "> A seq=1 ack=1 win=5760 len=5", "wait 20"],
    "starts-over": HANDSHAKE + ["> A seq=1 ack=1 win=5760 len=100", "wait 100", "> S seq=500000 win=5760 mss=1440", "wait 20", "> R seq=101 win=0", "wait 20", "> S seq=500000 win=5760 mss=1440", "wait 50"],
    "no-connection": ["app gone", "> S seq=0 win=5760", "wait 20", "> A seq=5 ack=77 win=5760 len=10", "wait 20", "> F seq=5 win=5760 len=10", "wait 20", "> R seq=5 win=5760", "wait 20", "> SA seq=5 ack=9 win=5760", "wait 20"],
    "bad-ack": HANDSHAKE + ["> A seq=1 ack=5000 win=5760", "wait 20", "> A seq=1 ack=5000 win=5760 len=10", "wait 20", "> P seq=1 win=5760 len=10", "wait 100", "> A seq=1 ack=1 win=5760 len=10", "wait 100"],
    "bad-handshake": ["> S seq=0 win=5760 mss=1440", "wait 20", "> A seq=1 ack=5000 win=5760", "wait 20", "> A seq=1 ack=1 win=5760 len=10", "wait 50"],
    "no-mss": ["> S seq=0 win=5760", "wait 20", "> A seq=1 ack=1 win=5760", "wait 20", "app send 2000", "wait 20", "> A seq=1 ack=2001 win=5760", "wait 20"],
    "delayed-ack": HANDSHAKE + QUICK + ["wait 400", "> A seq=1701 ack=1 win=5760 len=1440", "wait 5", "> A seq=3141 ack=1 win=5760 len=1440", "wait 100", "> A seq=4581 ack=1 win=5760 len=1440", "wait 100",
                                        "> A seq=6021 ack=1 win=5760 len=1440", "wait 3", "> A seq=7461 ack=1 win=5760 len=1440", "wait 3", "> A seq=8901 ack=1 win=5760 len=1440", "wait 100"],
    "small-window": ["> S seq=0 win=600 mss=1440", "wait 20", "> A seq=1 ack=1 win=600", "wait 20", "app send 2000", "wait 20", "> A seq=1 ack=301 win=600", "wait 20", "> A seq=1 ack=901 win=600", "wait 20",
                     "> A seq=1 ack=1501 win=600", "wait 50"],
    "part-window": ["> S seq=0 win=2000 mss=1440", "wait 20", "> A seq=1 ack=1 win=2000", "wait 20", "app send 5000", "wait 20", "> A seq=1 ack=1441 win=2000", "wait 20", "> A seq=1 ack=2001 win=2000", "wait 50"],
}


def checksum(data):
    data += b"\0" * (len(data) % 2)
    s = sum(struct.unpack(f">{len(data) // 2}H", data))
    while s >> 16:
        s = (s & 0xffff) + (s >> 16)
    return ~s & 0xffff


def fields(words):
    return {k: int(v) for k, v in (w.split("=") for w in words)}


class Wire:
    """A guest at the other end of a TUN interface."""
    def __init__(self):
        import fcntl
        self.fd = os.open("/dev/net/tun", os.O_RDWR)
        fcntl.ioctl(self.fd, 0x400454ca, struct.pack("16sH", b"guest0", 0x1001))   # TUNSETIFF, IFF_TUN | IFF_NO_PI
        for cmd in (f"addr add {SERVER}/24 dev guest0", "link set guest0 up"):
            subprocess.run(["ip", *cmd.split()], check=True)
        self.lock, self.lines, self.start, self.port = threading.Lock(), [], 0.0, 0
        self.isn, self.iss = 0, None
        threading.Thread(target=self.listen, daemon=True).start()

    def note(self, text):
        self.lines.append((time.monotonic() - self.start, text))

    def listen(self):
        while True:
            p = os.read(self.fd, 65536)
            with self.lock:
                if p[0] >> 4 != 4 or p[9] != 6 or struct.unpack(">H", p[22:24])[0] != self.port:
                    continue
                seq, ack = struct.unpack(">II", p[24:32])
                flags, win = p[33], struct.unpack(">H", p[34:36])[0]
                length = len(p) - 20 - (p[32] >> 4) * 4
                if flags & 2:
                    self.iss = seq
                iss = self.iss if self.iss is not None else 0
                names = "".join(n for n in "SFRPA" if flags & FLAGS[n]).replace("P", "")
                self.note(f"< {names} seq={(seq - iss) & 0xffffffff} ack={(ack - self.isn) & 0xffffffff if flags & 16 else 0} len={length}" + (" win=0" if win == 0 and not flags & 4 else ""))

    def send(self, words):
        f = {"ack": 0, "len": 0, "win": 0, **fields(words[1:])}
        with self.lock:
            flags = sum(FLAGS[c] for c in words[0])
            ack = ((self.iss or 0) + f["ack"]) & 0xffffffff if flags & 16 else 0
            options = struct.pack(">BBH", 2, 4, f["mss"]) if "mss" in f else b""
            tcp = struct.pack(">HHIIBBHHH", self.port, PORT, (self.isn + f["seq"]) & 0xffffffff, ack, (20 + len(options)) // 4 << 4, flags, f["win"], 0, 0) + options + bytes(f["len"])
            ips = socket.inet_aton(GUEST) + socket.inet_aton(SERVER)
            tcp = tcp[:16] + struct.pack(">H", checksum(ips + struct.pack(">HH", 6, len(tcp)) + tcp)) + tcp[18:]
            ip = struct.pack(">BBHHHBBH", 0x45, 0, 20 + len(tcp), 0, 0x4000, 64, 6, 0) + ips
            ip = ip[:10] + struct.pack(">H", checksum(ip)) + ip[12:]
            self.note("> " + " ".join(words))
            os.write(self.fd, ip + tcp)


def play(wire, number, steps):
    server = socket.create_server((SERVER, PORT))
    server.setblocking(False)
    state = {"conn": None, "stop": False}

    def app():
        while not state["stop"]:
            time.sleep(0.0005)
            if state["conn"] is None:
                try:
                    state["conn"] = server.accept()[0]
                    state["conn"].setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
                    state["conn"].setblocking(False)
                except OSError:
                    pass
            else:
                try:
                    state["conn"].recv(65536)
                except OSError:
                    pass
    thread = threading.Thread(target=app)
    with wire.lock:
        wire.lines, wire.start, wire.port, wire.iss, wire.isn = [], time.monotonic(), 20000 + number, None, 0x1000_0000
    thread.start()
    for step in steps:
        words = step.split()
        if words[0] == "wait":
            time.sleep(int(words[1]) / 1000)
        elif words[0] == ">":
            wire.send(words[1:])
        else:
            with wire.lock:
                wire.note(step)
            if words[1] == "send":
                state["conn"].send(bytes(int(words[2])))
            elif words[1] == "close":
                state["conn"].shutdown(socket.SHUT_WR)
            else:
                server.close()
    with wire.lock:
        wire.note("end")
        lines, wire.port = wire.lines, 0
    state["stop"] = True
    thread.join()
    if state["conn"]:
        state["conn"].setsockopt(socket.SOL_SOCKET, socket.SO_LINGER, struct.pack("ii", 1, 0))
        state["conn"].close()
    server.close()
    return "".join(f"{t * 1000:.1f} {text}\n" for t, text in lines)


def main():
    names = sys.argv[1:] or list(SCENARIOS)
    if os.environ.get("M5EMU_NET_ORACLE") != "inside":
        subprocess.run(["docker", "build", "-q", "-t", IMAGE, str(ROOT / "scripts/net-oracle")], check=True, stdout=subprocess.DEVNULL)
        sysctls = ["net.ipv4.tcp_congestion_control=reno", "net.ipv4.tcp_invalid_ratelimit=0", "net.ipv4.tcp_rmem=4096 262144 6291456"]
        return subprocess.run(["docker", "run", "--rm", "--network", "none", "--cap-add", "NET_ADMIN", "--device", "/dev/net/tun", "--user", "0", "-e", "M5EMU_NET_ORACLE=inside",
                               *[a for s in sysctls for a in ("--sysctl", s)], "-v", f"{ROOT / 'scripts/net-oracle'}:/oracle:ro", "-v", f"{OUT}:/out", IMAGE,
                               "sh", "-c", f"python3 -I /oracle/tcp.py {' '.join(names)}; chown {os.getuid()}:{os.getgid()} /out/*"]).returncode
    wire = Wire()
    kernel = os.uname().release
    for number, name in enumerate(names):
        text = play(wire, number, SCENARIOS[name])
        pathlib.Path(f"/out/{name}.txt").write_text(f"# Linux {kernel} (scripts/net-oracle/tcp.py {name})\n{text}")
        print(f"{name}: {sum(' < ' in line for line in text.splitlines())} segments")
    return 0


if __name__ == "__main__":
    sys.exit(main())
