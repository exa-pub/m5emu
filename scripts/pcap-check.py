#!/usr/bin/env python3
"""The emulated air and networks under a dissector that is not ours: run proofs with `--pcap`, as
regress.py runs them, and read each capture with Wireshark's tshark, in a container without
network.

    python3 scripts/pcap-check.py                         # the default proofs (DEFAULT below)
    python3 scripts/pcap-check.py core2-v1.3/uplink -j 2  # these proofs
    python3 scripts/pcap-check.py --pcap FILE [--psk PASSPHRASE:SSID]   # a capture that exists

It fails on a frame tshark calls malformed; on a wrong FCS, BLE CRC, IP, TCP, UDP or ICMP
checksum; on a protected 802.11 data frame that does not decrypt under the keys tshark derives
from the passphrase and the captured four-way handshake (the group key from its message 3); and on
an expert warning or error that EXPLAINED does not explain. It prints the frames per protocol, so
that a capture that lacks what it should cover shows.

The image (Debian's tshark, scripts/net-oracle/Dockerfile) is made on first use; a `tshark` on
the PATH is used with --local. The firmware and the binary are found as regress.py finds them.
"""
import argparse
import collections
import concurrent.futures
import pathlib
import re
import struct
import subprocess
import sys
import tempfile

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import regress  # noqa: E402

IMAGE = "m5emu-net-oracle:local"      # scripts/net-oracle/Dockerfile
# WiFi on every SoC with a radio, a second access point, power save and loss, the P4 through its
# co-processor; BLE as peripheral, central and scanner, by the chips' own controllers and `--ble`'s
DEFAULT = [
    "core2-v1.3/uplink", "core2-v1.3/downlink-jump", "core2-v1.3/uplink-jump", "cores3/coex-idf", "kevin-c3/uplink",
    "esp32-c5-touch-lcd-1.69/uplink-5ghz", "esp32-c6-lcd-1.69/uplink-he", "esp32-c6-lcd-1.69/uplink-ht", "esp32-s31-function-coreboard-1/uplink", "wtp4c5mp07s/wifi",
    "kevin-c3/roam", "esp32-c6-lcd-1.69/station-doze", "esp32-c5-touch-lcd-1.69/station-doze",
    "bread-compact-esp32/blehr-gatt", "bread-compact-esp32/blecent", "cores3/bleprph", "cores3/blecent", "esp-hi/bleprph",
    "esp32-c6-lcd-1.69/bleprph", "esp32-c6-lcd-1.69/bleprph-own", "esp32-c5-touch-lcd-1.69/ble-scan", "esp32-c5-touch-lcd-1.69/ble-scan-own",
]
KEYS = ["m5emu-wifi:M5EMU", "m5emu-lab:Lab", "qwertyui:M5EMU"]
# expert messages that are not the model's mistake: (pattern, why)
EXPLAINED = [
    (r"window specified by the receiver is now completely full|Zero Window segment", "a guest that reads slower than the server sends"),
    (r"Connection reset \(RST\)", "the closed network refuses connections; lwIP aborts what an application closes with data unread"),
    (r"DNS (query|response) retransmission", "mDNS probes and announcements go out several times by design (RFC 6762 8)"),
]
# ... and only in a run that moves the device on the radio medium
LOSS = [(r"suspected\) (retransmission|fast retransmission|spurious|out-of-order)|Previous segment\(s\) not captured|ACKed segment that wasn't captured", "loss on the modelled radio, and TCP's recovery from it")]
FIELDS = ["frame.number", "frame.interface_name", "frame.protocols", "_ws.malformed", "_ws.expert.severity", "_ws.expert.message",
          "wlan.fcs.status", "btle.crc.incorrect", "ip.checksum.status", "tcp.checksum.status", "udp.checksum.status", "icmp.checksum.status",
          "wlan.fc.type_subtype", "wlan.fc.protected", "wlan.ra", "wlan.mesh.control_field"]
BAD = "0"             # a checksum status: 0 bad, 1 good, 2 unverified, 3 not present
WARNING = 0x600000    # expert severities: note 0x400000, warning, error 0x800000


def tshark(pcap, args, extra):
    options = ["-o", "wlan.enable_decryption:TRUE", "-o", "wlan.check_checksum:TRUE", "-o", "ip.check_checksum:TRUE", "-o", "tcp.check_checksum:TRUE", "-o", "udp.check_checksum:TRUE"]
    for key in args.psk or KEYS:
        options += ["-o", f'uat:80211_keys:"wpa-pwd","{key}"']
    if args.local:
        cmd = ["tshark", "-r", str(pcap)]
    else:
        cmd = ["docker", "run", "--rm", "--network", "none", "-v", f"{pcap.parent}:/pcap:ro", IMAGE, "tshark", "-r", f"/pcap/{pcap.name}"]
    return subprocess.run(cmd + options + extra, capture_output=True, text=True, check=True).stdout


def split(pcap, folder):
    """One file per interface that has packets: the same datagram on the air and on the wire is no
    retransmission."""
    data = pcap.read_bytes()
    head, files, at = bytearray(), {}, 0
    while at + 12 <= len(data):
        kind, length = struct.unpack_from("<II", data, at)
        block = data[at:at + length]
        if len(block) < length or length < 12:
            break
        if kind == 6:
            files.setdefault(struct.unpack_from("<I", block, 8)[0], bytearray(head)).extend(block)
        else:
            head += block
        at += length
    for interface, content in sorted(files.items()):
        path = folder / f"{pcap.stem}.{interface}.pcapng"
        path.write_bytes(content)
        yield path


def judge(pcap, args, lossy=False):
    """The problems of a capture and what it holds: a list of lines and a counter of protocols."""
    problems, held = [], collections.Counter()
    with tempfile.TemporaryDirectory() as folder:
        for part in split(pcap, pathlib.Path(folder)):
            more, here = judge_part(part, args, EXPLAINED + (LOSS if lossy else []))
            problems += more
            held.update(here)
    return problems, held


def judge_part(pcap, args, explained):
    out = tshark(pcap, args, ["-T", "fields", "-E", "separator=\t", "-E", "occurrence=a", "-E", "aggregator=\x1f"] + [a for f in FIELDS for a in ("-e", f)])
    problems, held = collections.Counter(), collections.Counter()
    first, name = {}, ""
    def problem(text, number):
        problems[text] += 1
        first.setdefault(text, number)
    for line in out.splitlines():
        f = dict(zip(FIELDS, line.split("\t")))
        number = f["frame.number"]
        protocols = f["frame.protocols"].split(":")
        name = f["frame.interface_name"]
        held[f"{name}/{protocols[-1]}"] += 1
        if f["_ws.malformed"]:
            problem(f"malformed ({':'.join(protocols[1:])})", number)
        for check in ("wlan.fcs", "ip.checksum", "tcp.checksum", "udp.checksum", "icmp.checksum"):
            if BAD in f[f"{check}.status"].split("\x1f"):
                problem(f"bad {check}", number)
        if f["btle.crc.incorrect"]:
            problem("bad btle crc", number)
        # a protected data frame with a payload has to decrypt, unless Wireshark took the CCMP header
        # for a mesh header (a guess of its own, from the bytes: QoS Control says there is none)
        if not f["wlan.mesh.control_field"] and f["wlan.fc.protected"] in ("1", "True") and f["wlan.fc.type_subtype"].startswith("0x002") and "llc" not in protocols:
            problem("not decrypted (" + ("group" if f["wlan.ra"].startswith("ff") else "unicast") + ")", number)
        for severity, message in zip(f["_ws.expert.severity"].split("\x1f"), f["_ws.expert.message"].split("\x1f")):
            if severity and int(severity, 0) >= WARNING and not any(re.search(p, message) for p, _ in explained):
                problem(f"{'error' if int(severity, 0) >= 0x800000 else 'warning'}: {re.sub(r'[0-9]+', 'N', message)}", number)
    return [f"{name}: {text}: {n} (first in its frame {first[text]})" for text, n in problems.most_common()], held


def capture(p, args):
    images, why = regress.image_args(p)
    name = f"{p['device']}/{p['name']}"
    if images is None:
        return name, [why] if args.strict else [], {}
    pcap = pathlib.Path(args.out).resolve() / f"{p['device']}-{p['name']}.pcapng"
    pcap.parent.mkdir(parents=True, exist_ok=True)
    cmd = regress.base_cmd(args, p["device"]) + ["--seconds", str(p["seconds"]), "--pcap", str(pcap)]
    with tempfile.NamedTemporaryFile("w", suffix=".txt") as script:
        if p.get("script"):
            script.write(p["script"])
            script.flush()
            cmd += ["--script", script.name]
        run = subprocess.run(cmd + images, capture_output=True, cwd=regress.ROOT)
    pcap.with_suffix(".log").write_bytes(run.stdout + run.stderr)
    if run.returncode:
        return name, [f"the run failed: {run.stderr.decode(errors='replace').strip()[-300:]}"], {}
    problems, held = judge(pcap, args, bool(re.search(r"world (move )?device", p.get("script", ""))))
    if not args.keep and not problems:
        pcap.unlink()
    return name, problems, held


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("proof", nargs="*", help="DEVICE/PROOF (default: a set that covers every radio)")
    ap.add_argument("--pcap", action="append", type=pathlib.Path, help="read this capture instead of running proofs")
    ap.add_argument("--psk", action="append", help="PASSPHRASE:SSID of the captured network")
    ap.add_argument("--bin", default=regress.find_bin())
    ap.add_argument("--out", default=str(regress.ROOT / "target/pcap"))
    ap.add_argument("--keep", action="store_true", help="keep the captures without problems too")
    ap.add_argument("--strict", action="store_true", help="a proof without its firmware is a failure")
    ap.add_argument("--local", action="store_true", help="use the tshark on the PATH")
    ap.add_argument("-j", type=int, default=2)
    args = ap.parse_args()
    if not args.local:
        subprocess.run(["docker", "build", "-q", "-t", IMAGE, str(regress.ROOT / "scripts/net-oracle")], check=True, stdout=subprocess.DEVNULL)
    if args.pcap:
        results = [(str(p), *judge(p.resolve(), args, True)) for p in args.pcap]
    else:
        wanted = args.proof or DEFAULT
        by_name = {f"{p['device']}/{p['name']}": p for p in regress.proofs()}
        unknown = [w for w in wanted if w not in by_name]
        if unknown:
            ap.error(f"no such proof: {', '.join(unknown)}")
        with concurrent.futures.ThreadPoolExecutor(args.j) as pool:
            results = list(pool.map(lambda w: capture(by_name[w], args), wanted))
    failed = False
    for name, problems, held in results:
        failed |= bool(problems)
        print(f"{'FAIL' if problems else 'ok  '} {name}: {sum(held.values())} frames; " + ", ".join(f"{k} {n}" for k, n in sorted(held.items())))
        for problem in problems:
            print(f"       {problem}")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
