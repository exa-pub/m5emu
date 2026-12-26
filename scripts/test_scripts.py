#!/usr/bin/env python3
"""Tests of the verdicts of scripts/regress.py and the generated parts of scripts/catalog.py:
what makes a proof fail, which golden pictures cannot tell a dead screen, and how coverage
names the chips a proof reached.

    python3 -m unittest discover -s scripts -p 'test_*.py'
"""
import hashlib
import importlib
import json
import pathlib
import shutil
import subprocess
import sys
import tempfile
import types
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import catalog  # noqa: E402
import complaints  # noqa: E402
import doclint  # noqa: E402
import pinshare  # noqa: E402
import qr  # noqa: E402
import regress  # noqa: E402
import wiring_firmware  # noqa: E402
import wiring_probe  # noqa: E402
import wiring_sources  # noqa: E402
idf_tests = importlib.import_module("idf-tests")
esp_hal_tests = importlib.import_module("esp-hal-tests")

BLACK, WHITE, RED = (0, 0, 0), (255, 255, 255), (255, 0, 0)


def picture(w, h, background, marks=()):
    """A thumbnail of `background` with `marks`: (x0, y0, x1, y1, colour) rectangles."""
    rows = [bytearray(bytes(background) * w) for _ in range(h)]
    for x0, y0, x1, y1, colour in marks:
        for y in range(y0, y1):
            for x in range(x0, x1):
                rows[y][x * 3:x * 3 + 3] = bytes(colour)
    return w, h, [bytes(r) for r in rows]


# a white screen with a black block of 20 x 10 of 96 x 54 pixels (3.9 % of them)
TEXT = picture(96, 54, WHITE, [(10, 10, 30, 20, BLACK)])
END = "[emu] 10.000 s emulated, 123 instructions, 0 resets\n"


class FetchFirmware(unittest.TestCase):
    """scripts/fetch-firmware.sh on a tree of one family whose image is built with an ELF."""

    def fetch(self, tree):
        return subprocess.run(["sh", str(tree / "scripts/fetch-firmware.sh")], capture_output=True, text=True,
                              env={"PATH": "/usr/bin:/bin", "M5EMU_FIRMWARE_DIR": str(tree / "firmware")})

    def test_the_elf_a_proof_names_comes_with_the_built_image(self):
        with tempfile.TemporaryDirectory() as tmp:
            tree = pathlib.Path(tmp)
            family, built = tree / "devices/v/src/f", tree / "firmware/v/f"
            family.mkdir(parents=True), (tree / "scripts").mkdir()
            shutil.copy(regress.ROOT / "scripts/fetch-firmware.sh", tree / "scripts")
            (family / "device.toml").write_text('[[device]]\nid = "d"\n')
            (family / "firmware.toml").write_text('[[firmware]]\nname = "x"\nformat = "merged-bin"\nfile = "x.bin"\n'
                                                  'build = "scripts/build.sh"\n[[firmware.proof]]\nname = "p"\nelf = "x.elf"\n')
            build = tree / "scripts/build.sh"
            build.write_text('echo image > "$1"\necho symbols > "${1%.bin}.elf"\n')
            # a clean cache
            self.assertIn("building", self.fetch(tree).stdout)
            self.assertEqual(sorted(f.name for f in built.iterdir()), ["x.bin", "x.elf"])
            self.assertIn("have", self.fetch(tree).stdout)
            # a cache from before the proof named the ELF
            (built / "x.elf").unlink()
            self.assertIn("building", self.fetch(tree).stdout)
            self.assertTrue((built / "x.elf").exists())
            # a build that leaves none is an error, not a proof that is missing later
            (built / "x.elf").unlink()
            build.write_text('echo image > "$1"\n')
            self.assertNotEqual(self.fetch(tree).returncode, 0)

    def test_a_replaced_file_is_named_and_not_kept_and_the_rest_is_fetched(self):
        with tempfile.TemporaryDirectory() as tmp:
            tree = pathlib.Path(tmp)
            family, got = tree / "devices/v/src/f", tree / "firmware/v/f"
            family.mkdir(parents=True), (tree / "scripts").mkdir()
            shutil.copy(regress.ROOT / "scripts/fetch-firmware.sh", tree / "scripts")
            entries = []
            for name, recorded in [("a.bin", b"the old build"), ("b.bin", b"b.bin")]:
                (tree / name).write_bytes(name.encode())
                entries.append(f'[[firmware]]\nname = "{name}"\nformat = "merged-bin"\nurl = "{(tree / name).as_uri()}"\n'
                               f'sha256 = "{hashlib.sha256(recorded).hexdigest()}"\n')
            (family / "firmware.toml").write_text("".join(entries))
            run = self.fetch(tree)
            self.assertNotEqual(run.returncode, 0)
            self.assertIn("a.bin: not the recorded image", run.stderr)
            self.assertIn("the vendor published a new build", run.stderr)
            self.assertNotIn("b.bin", run.stderr)
            self.assertEqual([f.name for f in got.iterdir()], ["b.bin"])


class FirmwareUrls(unittest.TestCase):
    """catalog.py refuses a firmware address whose file can change under its sha256."""
    SHA = "9346dd13d6519eed7a6429a9151ffd791c404a13"

    def errors(self, url, part=None):
        fw = {"name": "x", "kind": "factory", "format": "merged-bin", "url": url}
        if part:
            fw["parts"] = [{"offset": 0, "url": part}]
        catalog.errors.clear()
        catalog.check_firmware("f.toml", [fw], [])
        found = list(catalog.errors)
        catalog.errors.clear()
        return found

    def test_a_branch_is_refused(self):
        pinned = f"https://github.com/o/r/raw/{self.SHA}/fw/a.bin"
        for ref in ["main", "master", "chore/adopt-repo-template", "refs/heads/main", "v1.0", self.SHA[:12]]:
            for url in [f"https://github.com/o/r/raw/{ref}/fw/a.bin", f"https://raw.githubusercontent.com/o/r/{ref}/fw/a.bin"]:
                self.assertIn("names no commit", "".join(self.errors(url)), url)
                self.assertIn("names no commit", "".join(self.errors(pinned, part=url)), url)
        self.assertEqual(len(self.errors("https://github.com/o/r/releases/latest/download/a.bin")), 1)
        # a directory named like a commit does not pin the branch before it
        self.assertEqual(len(self.errors(f"https://raw.githubusercontent.com/o/r/main/{self.SHA}/a.bin")), 1)

    def test_a_commit_a_release_and_another_host_are_accepted(self):
        for url in [f"https://github.com/o/r/raw/{self.SHA}/fw/a.bin", f"https://raw.githubusercontent.com/o/r/{self.SHA}/a%20b.bin",
                    "https://github.com/o/r/releases/download/v1.0/a.bin", "https://example.com/firmware/master/a.bin"]:
            self.assertEqual(self.errors(url, part=url), [], url)

    def test_what_curl_would_not_take_is_refused(self):
        for name in ["a b.bin", "[a].bin", "\u7248.bin"]:
            self.assertIn("percent-encoded", "".join(self.errors(f"https://example.com/{name}")), name)


class Pictures(unittest.TestCase):
    def test_png_round_trip_and_thumbnail(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = pathlib.Path(tmp) / "p.png"
            regress.write_png(path, *picture(320, 240, RED, [(0, 0, 160, 240, WHITE)]))
            w, h, rows = regress.read_png(path)
            self.assertEqual((w, h), (320, 240))
            tw, th, thumb = regress.thumbnail(w, h, rows)
            self.assertEqual((tw, th), (96, 72))
            self.assertEqual(thumb[0][:3], bytes(WHITE))
            self.assertEqual(thumb[0][-3:], bytes(RED))

    def test_content_is_what_a_flat_or_black_screen_gets_wrong(self):
        self.assertEqual(regress.dominant(TEXT), WHITE)
        self.assertAlmostEqual(regress.content(TEXT), 200 / (96 * 54))
        self.assertEqual(regress.content(picture(96, 54, RED)), 0)
        # mostly black: the black screen and the dominant colour are the same
        self.assertAlmostEqual(regress.content(picture(96, 54, BLACK, [(0, 0, 96, 2, WHITE)])), 192 / (96 * 54))

    def test_a_flat_or_black_screen_never_passes_a_golden_with_content(self):
        p = {"name": "x"}
        self.assertEqual(regress.verdict(TEXT, TEXT, p)[0], [])
        for dead in (picture(96, 54, WHITE), picture(96, 54, BLACK)):
            problems, _ = regress.verdict(dead, TEXT, p)
            self.assertTrue(any("blank" in s for s in problems), problems)
            self.assertTrue(any("differs" in s for s in problems), problems)
        # the default share of 8 % would let the white screen through: half the content is the limit
        self.assertEqual(regress.limits(TEXT, p), (regress.TOLERANCE, regress.content(TEXT) / 2))
        self.assertEqual(regress.golden_problems(TEXT, p), [])

    def test_a_blank_golden_needs_the_proof_to_say_so(self):
        blank = picture(96, 54, RED)
        self.assertIn("golden is blank", regress.golden_problems(blank, {})[0])
        self.assertEqual(regress.golden_problems(blank, {"blank": True}), [])
        self.assertEqual(regress.verdict(blank, blank, {"blank": True})[0], [])
        self.assertTrue(regress.verdict(blank, blank, {})[0])

    # a cross in the middle, a small mark in one corner: 1.2 % of the pixels, far below any limit
    MARKED = picture(96, 54, BLACK, [(28, 25, 68, 29, WHITE), (46, 7, 50, 47, WHITE), (4, 4, 12, 8, RED)])

    def test_a_damaged_screen_within_the_limits_fails(self):
        golden = self.MARKED
        self.assertEqual(regress.verdict(golden, golden, {})[0], [])
        self.assertEqual(regress.blind_to(golden, {}), [])
        for name, damage in regress.DAMAGES.items():
            got = damage(golden)
            if "shifted" not in name:
                diff, (tol, pix) = regress.compare(got, golden), regress.limits(golden, {})
                self.assertTrue(diff[0] <= tol and diff[1] <= pix, name)
                self.assertIn(f"screen is no nearer to its golden than to it {name}", regress.verdict(got, golden, {})[0])
            self.assertTrue(regress.verdict(got, golden, {})[0], name)

    def test_what_differs_elsewhere_does_not_count_for_a_damaged_golden(self):
        # a mark that comes and goes in the middle, as wide as the one that tells
        w, h, rows = self.MARKED
        got = w, h, [r if not 12 <= y < 16 else r[:3 * 40] + bytes(WHITE) * 16 + r[3 * 56:] for y, r in enumerate(rows)]
        self.assertGreater(regress.compare(got, self.MARKED)[1], 0.005)
        self.assertEqual(regress.verdict(got, self.MARKED, {})[0], [])

    def test_a_pixel_to_the_side_is_the_same_picture(self):
        self.assertEqual(regress.verdict(regress.shifted(self.MARKED, 1, 0), self.MARKED, {})[0], [])
        self.assertEqual(regress.sides(regress.shifted(self.MARKED, 1, 0), self.MARKED, regress.shifted(self.MARKED, 1, 0)), (0, None))

    def test_what_a_golden_cannot_tell(self):
        centred = picture(96, 54, BLACK, [(28, 10, 68, 14, WHITE)])
        self.assertEqual(regress.blind_to(centred, {}), ["mirrored", "with red and blue swapped"])
        self.assertEqual(regress.blind_to(centred, {"qr": "x"}), ["with red and blue swapped"])
        self.assertEqual(regress.verdict(regress.mirrored(centred), centred, {})[0], [])
        self.assertEqual(regress.blind_to(picture(96, 54, RED), {}), [n for n in regress.DAMAGES if n != "with red and blue swapped"])
        self.assertEqual(regress.blindness([("a", ["mirrored"]), ("a", []), ("b", ["mirrored"])]),
                         ["2 of 3 goldens are the same mirrored; 1 of 2 devices have no other"])
        self.assertEqual(regress.shifted(centred, 5, 8), picture(96, 54, BLACK, [(33, 18, 73, 22, WHITE)]))

    def test_sizes_that_differ_fail(self):
        problems, diff = regress.verdict(picture(96, 72, WHITE), TEXT, {})
        self.assertIsNone(diff)
        self.assertIn("96x72", problems[0])


class ScrollingLines(unittest.TestCase):
    """A screen of 96x54 with a face that stands still and two lines that scroll at their own
    speed, as xiaozhi's; `at` is the moment."""
    FACE = [(40, 20, 44, 26, WHITE), (54, 20, 62, 26, RED)]

    @staticmethod
    def screen(at, line=WHITE, back=BLACK, face=FACE):
        def text(y, speed, period):
            marks = [((x * x * 7 + 5) % 97 + k * 97 - at * speed % period, 3) for x in range(9) for k in range(3)]
            return [(max(0, x), y, min(96, x + n), y + 4, line) for x, n in marks if 0 < x + n and x < 96]
        return picture(96, 54, back, face + text(4, 3, 97) + text(46, 5, 194))

    def judge(self, change=lambda pic: pic, **kind):
        golden = self.screen(1000)
        problems = regress.scrolled([change(self.screen(at, **kind)) for at in range(150)], golden, {})[0]
        return ["no line scrolls"] if problems is None else problems

    def test_another_phase_passes(self):
        self.assertTrue(regress.verdict(self.screen(0), self.screen(1000), {})[0])
        self.assertEqual(regress.moving([self.screen(at) for at in range(150)]), [[4, 8], [46, 50]])
        self.assertEqual(self.judge(), [])

    def test_a_wrong_screen_fails_at_every_phase(self):
        flip = lambda pic: (pic[0], pic[1], [b"".join(r[i:i + 3] for i in range(len(r) - 3, -1, -3)) for r in pic[2]])
        self.assertTrue(self.judge(flip))
        self.assertTrue(self.judge(lambda pic: (pic[0], pic[1], pic[2][::-1])))
        self.assertTrue(self.judge(line=RED))
        self.assertTrue(self.judge(back=RED))
        self.assertTrue(self.judge(face=[]))
        self.assertTrue(self.judge(lambda pic: picture(96, 54, BLACK)))
        self.assertTrue(self.judge(line=BLACK))

    def test_a_glass_mounted_sideways(self):
        golden, pics = regress.turned(self.screen(1000)), [regress.turned(self.screen(at)) for at in range(150)]
        self.assertEqual(regress.turned(golden), self.screen(1000))
        self.assertEqual(regress.scrolled(pics, golden, {})[0], [])
        self.assertTrue(regress.scrolled([(w, h, rows[::-1]) for w, h, rows in pics], golden, {})[0])

    def test_a_line_half_like_its_own_mirror_image(self):
        # letters of the same height at the same pace, one in five of them wider: of the mirrored
        # line some moment has more than half right, which was once enough
        def line(at):
            marks = [((x * 7 - at) % 140 - 7, 6 if x % 5 == 0 else 3 + x % 5 % 2) for x in range(20)]
            return picture(96, 54, BLACK, [(max(0, x), 20, min(96, x + n), 28, WHITE) for x, n in marks if 0 < x + n and x < 96])
        pics, golden = [line(at) for at in range(0, 150, 2)], line(1000)
        wrong = regress.mirrored(golden)
        band = lambda pic: (96, 8, pic[2][20:28])
        self.assertLess(min(regress.near(band(q), band(wrong)) for q in pics), regress.content(band(wrong)) / 2)
        self.assertEqual(regress.scrolled(pics, golden, {})[0], [])
        self.assertIn("mirrored", "".join(regress.scrolled(pics, wrong, {})[0]))
        self.assertIn("upside down", "".join(regress.scrolled([regress.turned(q) for q in pics], regress.turned(wrong), {})[0]))

    def test_a_still_part_that_is_mirrored_under_a_line_that_is_not(self):
        # each part answers for itself
        golden, still = self.screen(1000), lambda pic: regress.mirrored(pic)[2][8:46]
        pics = [(w, h, rows[:8] + still((w, h, rows)) + rows[46:]) for w, h, rows in (self.screen(at) for at in range(150))]
        self.assertTrue(regress.scrolled(pics, golden, {})[0])

    def test_a_screen_that_mostly_moves_is_no_scrolling_line(self):
        self.assertIsNone(regress.scrolled([picture(96, 54, BLACK), picture(96, 54, WHITE)], self.screen(0), {})[0])


class QrCodes(unittest.TestCase):
    """scripts/qr.py on the code of M5Stack's UIFlow2 start page, a row of modules a number."""
    SYMBOL = [f"{int(row, 16):029b}" for row in (
        "1fc0467f 105f2441 175a935d 17435a5d 1740b25d 1041ef41 1fd5557f 000a2d00 0ecfd006 03390ff9 "
        "1b795c5e 07894101 1edc2aaf 1ba4926f 08ebaf39 0a11dd58 05ed1d3b 0a019928 12d2b97c 049b0fec "
        "0a5cdff6 0015831b 1fc20b56 10587510 174a65fd 17555e1e 175f3d29 105e915a 1fcdb362 ").split()]
    TEXT = "https://uiflow2.m5stack.com/"

    def screen(self, symbol, dark=BLACK, light=WHITE, unit=4):
        n = len(symbol) * unit
        return picture(n + 40, n + 60, light, [(20 + x * unit, 20 + y * unit, 24 + x * unit, 24 + y * unit, dark) for y, row in enumerate(symbol) for x, m in enumerate(row) if m == "1"])

    def test_upright_turned_mirrored_and_inverted(self):
        symbol = self.SYMBOL
        self.assertEqual(qr.read(self.screen(symbol)), [self.TEXT])
        self.assertEqual(qr.read(self.screen(["".join(r) for r in zip(*symbol[::-1])])), [self.TEXT], "a quarter turn")
        self.assertEqual(qr.read(self.screen([r[::-1] for r in symbol])), [], "mirrored")
        self.assertEqual(qr.read(self.screen(symbol, WHITE, BLACK)), ["inverted: " + self.TEXT])
        self.assertEqual(qr.read(self.screen([r[4:] + r[:4] for r in symbol])), [], "wrapped by four modules")


class Complaints(unittest.TestCase):
    """What counts as a complaint of the firmware, and that the list explains by message."""

    def test_what_is_a_complaint(self):
        for line, text in [("\x1b[0;31mE (871) sdmmc_common: send_op_cond (1) returned 0x107\x1b[0m", "sdmmc_common: send_op_cond (1) returned 0x107"),
                           ("W MSPI Timing: tuning fail, best point is fallen back to index 5", None), ("[  1195][E][SD_MMC.cpp:138] begin(): no card", "[SD_MMC.cpp:138] begin(): no card"),
                           ("[E][component:204]: aic3104 was marked as failed", "component:204]: aic3104 was marked as failed"), ("I (9656) phy: error: chgp_cal no done!!!", "phy: error: chgp_cal no done!!!"),
                           ("Guru Meditation Error: Core  0 panic'ed (LoadProhibited).", None), ("rst:0x8 (TG1WDT_SYS_RST),boot:0x8 (SPI_FAST_FLASH_BOOT)", None)]:
            self.assertEqual(complaints.complaints(f"I (1) main: hello\r\n{line}\r\n"), [text or line])
        for line in ["I (45) temperature_sensor: Range [-10°C ~ 80°C], error < 1°C", "[D][preferences:148]: Writing 1 items: 0 cached, 1 written, 0 failed",
                     "rst:0x1 (POWERON),boot:0x8 (SPI_FAST_FLASH_BOOT)", "I (413) MCP: Add tool: self.reboot [user]"]:
            self.assertEqual(complaints.complaints(line), [], line)

    def test_two_cores_lines_run_together_count_each(self):
        self.assertEqual(complaints.complaints("I (9) a: b[uart0] E (3) x: bad"), ["x: bad"])

    def test_the_list_explains_no_fault_of_the_hardware(self):
        known = complaints.entries()
        for line in ["phy: error: pll_cal exceeds 2ms!!!", "phy: error: chgp_cal no done!!!", "ocode_init: o_code calibration fail", "W MSPI Timing: tuning fail, best point is fallen back to index 5",
                     "hex_psram: good-die     : 0x04 (Fail)", "qmi: Accelerometer self-test failed!", "temperature_sensor: Exceeding temperature measure range.", "CST3530: read_cfg failed after retries",
                     "task_wdt: Task watchdog got triggered.", "Guru Meditation Error: Core  0 panic'ed (LoadProhibited).", "rst:0x8 (TG1WDT_SYS_RST),boot:0x8 (SPI_FAST_FLASH_BOOT)"]:
            self.assertIsNone(complaints.explain(line, known), line)
        self.assertEqual(complaints.explain("phy_init: failed to load RF calibration data (0x1102), falling back", known)["class"], "silicon")


class Verdicts(unittest.TestCase):
    def test_an_unexplained_complaint_fails_only_strictly(self):
        out = "E (5) codec: chip does not answer\nW (6) phy_init: failed to load RF calibration data (0x1102)\n"
        r = self.judge({"name": "x", "seconds": 10}, out=out)
        self.assertEqual((r["status"], r["complaints"]), ("pass", ["codec: chip does not answer"]))
        r = self.judge({"name": "x", "seconds": 10}, out=out, strict=True)
        self.assertEqual(r["status"], "FAIL")
        self.assertIn("1 unexplained", r["why"])

    def judge(self, p, out="", err=END, code=0, end=None, strict=False):
        args = types.SimpleNamespace(update=False, strict=strict)
        r = dict(p, status="pass", why="", wall=1.0, emulated=0.0, mips=0.0, resets=0)
        with tempfile.TemporaryDirectory() as tmp:
            run = {"out": out, "err": err, **({"end": end} if end is not None else {})}
            return regress.check(dict(p, screen=False), args, run, code, pathlib.Path(tmp), r)

    def test_a_complete_run_with_its_lines_passes(self):
        r = self.judge({"name": "x", "seconds": 10, "console": ["ready"]}, out="boot\nready\n")
        self.assertEqual((r["status"], r["why"]), ("pass", ""))
        self.assertEqual(r["emulated"], 10.0)

    def test_a_run_that_stops_early_fails(self):
        r = self.judge({"name": "x", "seconds": 10}, err="[emu] 3.250 s emulated, 9 instructions, 0 resets\n")
        self.assertEqual(r["status"], "FAIL")
        self.assertIn("stopped at 3.250 s of 10 s", r["why"])
        self.assertEqual(self.judge({"name": "x", "seconds": 10}, err="")["status"], "FAIL")

    def test_the_end_line_of_the_boot_is_not_the_runs(self):
        # a run loaded from a snapshot: its own log ended early, the boot's says 10 s
        r = self.judge({"name": "x", "seconds": 10}, err="[emu] 2.000 s emulated, 9 instructions, 0 resets\n" + END,
                       end="[emu] 2.000 s emulated, 9 instructions, 0 resets\n")
        self.assertEqual(r["status"], "FAIL")

    def test_an_emulator_fault_fails_whatever_was_printed(self):
        for line in ("[emu] instruction 0x00f0 at 0x40080000 (main) is not implemented: stopped; reset to restart",
                     "[emu] stopped: Ebreak(1074266112)", "[emu] co-processor ESP32-C6 stopped: Unimplemented(1, 2)",
                     "thread 'main' panicked at src/x.rs:1:1:"):
            r = self.judge({"name": "x", "seconds": 10, "console": ["ready"]}, out="ready\n", err=line + "\n" + END)
            self.assertEqual(r["status"], "FAIL", line)
            self.assertIn("emulator fault", r["why"])
        self.assertIn("exit 1", self.judge({"name": "x", "seconds": 10}, code=1)["why"])

    def test_a_firmware_crash_or_an_unexpected_reset_fails(self):
        p = {"name": "x", "seconds": 10, "console": ["ready"]}
        r = self.judge(p, out="ready\nGuru Meditation Error: Core  0 panic'ed (LoadProhibited)\n")
        self.assertIn("the firmware crashed", r["why"])
        self.assertIn("assert failed", self.judge(p, out="ready\nassert failed: xQueueSemaphoreTake queue.c:1709\n")["why"])
        reset = "[emu] 10.000 s emulated, 123 instructions, 1 resets\n"
        self.assertIn("1 chip resets, 0 expected", self.judge(p, out="ready\n", err=reset)["why"])
        self.assertEqual(self.judge(dict(p, resets=1), out="ready\n", err=reset)["status"], "pass")

    def test_console_lines_come_from_the_guest_only(self):
        # the emulator's echo of the script is not the firmware's output
        p = {"name": "x", "seconds": 10, "console": ["SCANNING"]}
        self.assertEqual(self.judge(p, err='[script] t=1.000s Serial("SCANNING")\n' + END)["status"], "FAIL")
        self.assertEqual(self.judge(p, out="SCANNING\n")["status"], "pass")

    def test_log_lines_come_from_the_emulator_but_not_the_script_echo(self):
        p = {"name": "x", "seconds": 10, "log": ["discovery complete"]}
        self.assertEqual(self.judge(p, err="[ble] peer: discovery complete\n" + END)["status"], "pass")
        self.assertEqual(self.judge(p, out="discovery complete\n")["status"], "FAIL")
        self.assertEqual(self.judge(p, err="[script] t=1.000s discovery complete\n" + END)["status"], "FAIL")

    def test_absent_lines_are_looked_for_everywhere(self):
        p = {"name": "x", "seconds": 10, "absent": ["Guru Meditation", "not a whole JPEG"]}
        self.assertEqual(self.judge(p)["status"], "pass")
        self.assertEqual(self.judge(p, out="Guru Meditation Error\n")["status"], "FAIL")
        self.assertEqual(self.judge(p, err="[usb] uvc: frame 3, 9 bytes, not a whole JPEG image\n" + END)["status"], "FAIL")


class ProofFields(unittest.TestCase):
    def errors(self, proof):
        devices = {"dev": {"id": "dev"}}
        return regress.check_proofs("f.toml", [{"name": "fw", "proof": [dict({"name": "p", "seconds": 5, "screen": False, "console": ["x"]}, **proof)]}], devices)

    def test_fields(self):
        self.assertEqual(self.errors({}), [])
        self.assertIn("not a proof field", self.errors({"colour": 1})[0])
        self.assertIn("log must be a list of strings", self.errors({"log": [1]})[0])
        self.assertIn("checks nothing", self.errors({"console": []})[0])
        self.assertEqual(self.errors({"console": [], "log": ["seen"]}), [])
        self.assertIn("checks no screen", self.errors({"blank": True})[0])
        self.assertIn("resets must be", self.errors({"resets": -1})[0])

    def test_a_blank_screen_needs_lines_besides(self):
        with tempfile.TemporaryDirectory() as tmp:
            old, regress.GOLDEN = regress.GOLDEN, pathlib.Path(tmp)
            try:
                regress.write_png(pathlib.Path(tmp) / "dev" / "p.png", *picture(96, 54, BLACK))
                self.assertIn("golden is blank", self.errors({"screen": True})[0])
                self.assertEqual(self.errors({"screen": True, "blank": True}), [])
                self.assertIn("blank needs console", self.errors({"screen": True, "blank": True, "console": []})[0])
            finally:
                regress.GOLDEN = old


class Coverage(unittest.TestCase):
    def test_a_run_file_becomes_an_entry(self):
        with tempfile.TemporaryDirectory() as tmp:
            f = pathlib.Path(tmp) / "c.json"
            f.write_text(json.dumps({"device": "d", "soc": "esp32", "parts": {"chips::power::axp192::Axp192": 4},
                                     "blocks": {"esp32": {"UART0": "model", "RTC": "both", "0x3ff4f000": "ram"}}}))
            self.assertEqual(regress.coverage_entry(f), {"parts": ["chips::power::axp192::Axp192"], "blocks": {"esp32": ["RTC", "UART0"]},
                                                         "unmodelled": {"esp32": ["0x3ff4f000", "RTC"]}})

    def test_written_coverage_keeps_what_did_not_pass_and_drops_what_is_gone(self):
        some = next(regress.proofs())
        key = f"{some['device']}/{some['name']}"
        with tempfile.TemporaryDirectory() as tmp:
            tmp = pathlib.Path(tmp)
            path = tmp / "coverage.json"
            path.write_text(json.dumps({"proofs": {key: {"parts": ["old"]}, "gone/proof": {"parts": []}}}))
            kept = regress.write_coverage([dict(some, status="FAIL")], tmp, path)
            self.assertEqual(kept, [key])
            self.assertEqual(json.loads(path.read_text())["proofs"], {key: {"parts": ["old"]}})
            (tmp / some["device"]).mkdir()
            (tmp / some["device"] / f"{some['name']}.coverage.json").write_text(json.dumps({"parts": {"p": 1}, "blocks": {}}))
            self.assertEqual(regress.write_coverage([dict(some, status="pass")], tmp, path), [])
            self.assertEqual(json.loads(path.read_text())["proofs"][key]["parts"], ["p"])

    def test_parts_name_their_chip_directories(self):
        chips = catalog.chip_dirs()
        self.assertEqual(catalog.chips_of("chips::power::axp192::Axp192", ["axp192"], chips), {"axp192"})
        self.assertEqual(catalog.chips_of("chips::audio::ChipOut<chips::audio::es8311::Es8311, chips::audio::ns4168::Ns4168>", [], chips) & {"es8311"}, {"es8311"})
        self.assertEqual(catalog.chips_of("panel:ST7789V2", ["st7789"], chips), {"st7789"})
        self.assertEqual(catalog.chips_of("chips::nowhere::thing::Thing", [], chips), set())

    def test_a_chip_section_is_counted_and_keeps_bullets_written_by_hand(self):
        with tempfile.TemporaryDirectory() as tmp:
            dir = pathlib.Path(tmp) / "thing"
            dir.mkdir()
            (dir / "mod.rs").write_text("//! A part.\n// the reset value is a guess\n#[test]\nfn a() {}\n")
            (dir / "README.md").write_text(
                "# Thing\n\n## For the model\n\n- A register ([src](https://example.com/x)).\n\n## Correctness\n\nold\n\n"
                "- E3: 9 unit tests here; stale.\n- E5: against a capture.\n  Second line.\n\n## Datasheets\n")
            body = catalog.chip_correctness("thing", "nowhere", dir, "yes", set(), set(), lambda keys: (0, 0), "../")
            self.assertIn("- E4: none: no proof runs on a device that carries it", body)
            self.assertIn("- E3: 1 unit test here", body)
            self.assertNotIn("9 unit tests", body)
            self.assertIn("- E2: the facts under *For the model*", body)
            self.assertIn("- E1: 1 guess marked in the code", body)
            self.assertTrue(body.rstrip().endswith("- E5: against a capture.\n  Second line."))


class DocSize(unittest.TestCase):
    def test_text_counts_what_a_reader_sees(self):
        plain = doclint.measure("# Title\n\nSome words here.\n")[0]
        linked = doclint.measure("# Title\n\nSome [words](https://example.com/a/very/long/path) **here**.\n")[0]
        self.assertEqual(plain, linked)

    def test_joining_lines_changes_nothing(self):
        self.assertEqual(doclint.measure("one two\nthree four\n")[0], doclint.measure("one two three four\n")[0])

    def test_generated_parts_and_diagrams_do_not_count(self):
        base = "# T\n\nText.\n"
        extra = ("\n## Correctness\n\n[Evidence](x.md) counted by `scripts/catalog.py` (other bullets are kept):\n\n"
                 "- E4: many words of counted evidence.\n\n```mermaid\nflowchart LR\n  a --> b\n```\n")
        self.assertEqual(doclint.measure(base)[0], doclint.measure(base + extra)[0])

    def test_classes_by_path(self):
        self.assertEqual(doclint.size_class("CLAUDE.md"), "S")
        self.assertEqual(doclint.size_class("crates/chips/src/touch/gt911/README.md"), "M")
        self.assertEqual(doclint.size_class("crates/soc/esp32/README.md"), "L")
        self.assertIsNone(doclint.size_class("docs/catalog.md"))

    def test_anchors_follow_github(self):
        with tempfile.TemporaryDirectory() as tmp:
            md = pathlib.Path(tmp) / "a.md"
            md.write_text("# Top\n\n## Determinism and the real-network boundary\n\n## Notes\n\n## Notes\n")
            self.assertEqual(catalog.anchors(md), {"top", "determinism-and-the-real-network-boundary", "notes", "notes-1"})


class Wiring(unittest.TestCase):
    COMMON = {"wiring": {"part": [{"id": "pmic", "chip": "axp192", "address": 0x34}, {"id": "rtc", "chip": "bm8563"}],
                         "lines": {"reset": {"from": "pmic.gpio4", "active": "low"}}}}

    def test_a_device_merges_its_wiring_by_id_as_board_kit_does(self):
        d = catalog.merge(self.COMMON, {"wiring": {"part": [{"id": "pmic", "chip": "axp2101"}, {"id": "rtc", "omit": True}, {"id": "mon", "chip": "ina3221"}],
                                                  "lines": {"reset": "pmic.aldo2"}}})
        self.assertEqual(d["wiring"]["part"], [{"id": "pmic", "chip": "axp2101", "address": 0x34}, {"id": "mon", "chip": "ina3221"}])
        self.assertEqual(d["wiring"]["lines"], {"reset": "pmic.aldo2"})
        # outside the wiring a list is replaced
        self.assertEqual(catalog.merge({"look": {"keys": [{"id": "a"}]}}, {"look": {"keys": [{"id": "b"}]}})["look"]["keys"], [{"id": "b"}])

    def test_the_wiring_section_marks_what_differs_by_device(self):
        a = {"id": "a", "wiring": {"bus": [{"id": "i2c", "kind": "i2c", "sda": 21, "scl": 22}], "key": [{"id": "boot", "pin": 0}],
                                   "lines": {"bl": {"from": "gpio5", "active": "low"}}, "part": [{"id": "lcd", "chip": "st7789", "backlight": "bl"}]}}
        b = catalog.merge(a, {"id": "b", "wiring": {"key": [{"id": "boot", "pin": 9}]}})
        text = catalog.wiring_section([a, b])
        self.assertIn("| 0 | key `boot` (a) |", text)
        self.assertIn("| 9 | key `boot` (b) |", text)
        self.assertIn("| 5 | lcd (st7789) backlight; line `bl` |", text)
        self.assertIn("- `bl`: gpio5, active low", text)


class SharedPins(unittest.TestCase):
    """scripts/pinshare.py: the classes of shared pins on made-up boards."""
    CORE2 = {"chip": {"soc": "esp32"}, "expansion": [[32, "Port A SDA"]], "wiring": {
        "bus": [{"id": "i2c", "kind": "i2c", "sda": 32, "scl": 33},
                {"id": "i2s", "kind": "i2s", "bclk": 12, "ws": 0, "dout": 2, "din": 34}],
        "part": [{"id": "mic", "chip": "microphone", "i2s": "i2s", "din": 34},
                 {"id": "amp", "chip": "ns4168", "i2s": "i2s", "dout": 2, "enable": "speaker"},
                 {"id": "rtc", "chip": "bm8563", "bus": "i2c", "address": 0x51}],
        "lines": {"speaker": 25}}}

    def classes(self, dev):
        return {pin: cls for pin, cls, _ in pinshare.shared(dev)}

    def test_a_pdm_clock_on_a_word_clock_and_the_other_uses_of_a_pin(self):
        got = self.classes(self.CORE2)
        self.assertEqual(got[0], ["strap-output", "pdm-on-ws"])
        self.assertEqual(got[12], ["strap-output"])
        self.assertEqual(got[32], ["header-bus"])
        self.assertNotIn(34, got, "a data line of one part is no sharing")
        self.assertNotIn(25, got, "a line one part reads")

    def test_two_parts_on_one_clock_and_what_no_class_explains(self):
        dev = {"chip": {"soc": "esp32s3"}, "wiring": {
            "bus": [{"id": "i2s", "kind": "i2s", "mclk": 2, "bclk": 17, "ws": 47, "dout": 15, "din": 16},
                    {"id": "spi", "kind": "spi", "sclk": 7, "mosi": 6, "miso": 8}],
            "part": [{"id": "dac", "chip": "es8311", "i2s": "i2s", "dout": 15},
                     {"id": "adc", "chip": "es7210", "i2s": "i2s", "din": 16},
                     {"id": "lcd", "chip": "st7789", "bus": "spi", "cs": 5, "dc": 8},
                     {"id": "touch", "chip": "ft6336u", "int": 7}]}}
        got = self.classes(dev)
        self.assertEqual((got[2], got[17], got[47]), (["shared-mclk"], ["i2s-duplex"], ["i2s-duplex"]))
        self.assertEqual(got[8], ["dc-on-miso"])
        self.assertEqual(got[7], ["unclassified"], "an interrupt on a bus clock")

    def test_flash_pins_and_the_board_kits_pdm_list(self):
        dev = {"chip": {"soc": "esp32s3", "package": "ESP32-S3R8"}, "wiring": {"key": [{"id": "a", "pin": 35}, {"id": "b", "pin": 28}]}}
        self.assertEqual(self.classes(dev), {28: ["flash-dual"], 35: ["flash-pin"]})
        dev["chip"]["psram"] = "quad"
        self.assertEqual(self.classes(dev), {28: ["flash-dual"]})
        self.assertIn("spm1423", pinshare.PDM)
        self.assertTrue(all(c in pinshare.CLASSES for c in ("unclassified", "pdm-on-ws")))

    def test_a_cameras_outputs_on_strapping_pins(self):
        dev = {"chip": {"soc": "esp32s3"}, "wiring": {
            "bus": [{"id": "dvp", "kind": "dvp", "xclk": 46, "pclk": 45, "vsync": 3, "href": 7, "data": [11, 9, 8, 10, 12, 18, 17, 16]}],
            "part": [{"id": "camera", "chip": "ov2640", "dvp": "dvp"}]}}
        got = self.classes(dev)
        self.assertEqual((got[45], got[3], got[46]), (["strap-camera"], ["strap-jtag"], ["strap-output"]))
        self.assertNotIn(7, got)

    def test_an_sd_cards_lines_on_strapping_pins(self):
        dev = {"chip": {"soc": "esp32s3"}, "wiring": {
            "bus": [{"id": "sd", "kind": "sdmmc", "clk": 48, "cmd": 45, "data": [47, 255, 255, 255]},
                    {"id": "spi", "kind": "spi", "sclk": 12, "mosi": 11, "miso": 13}],
            "part": [{"id": "sd", "part": "microSD", "bus": "sd"},
                     {"id": "card", "chip": "sdcard", "bus": "spi", "cs": 46},
                     {"id": "lcd", "chip": "st7789", "bus": "spi", "cs": 10, "dc": 0}]}}
        got = self.classes(dev)
        self.assertEqual((got[45], got[46]), (["strap-sd"], ["strap-sd"]))
        self.assertEqual(got[0], ["strap-output"], "a display's D/C is no card line")

    def test_the_tree_has_no_unexplained_shared_pin(self):
        self.assertEqual(pinshare.check(), [])


class IdfTests(unittest.TestCase):
    CASE = {"index": 3, "name": "timer (a) stops", "tags": "[gptimer]", "stages": 0}

    def test_a_verdict_is_unitys_line_and_a_failure_wins(self):
        line = "./components/t/main/test_t.c:41:timer (a) stops:"
        verdict = lambda text, case=self.CASE: idf_tests.verdict(text, case)[0]
        self.assertEqual(verdict(line + "PASS\r\n"), "PASS")
        self.assertEqual(idf_tests.verdict(line + "FAIL: Expected 1 Was 2\r\n" + line + "PASS\r\n", self.CASE), ("FAIL", "line 41: Expected 1 Was 2"))
        self.assertEqual(verdict("./t.c:1:another:PASS\r\n"), "TIMEOUT")
        self.assertEqual(verdict("abort() was called at PC 0x400\r\n" + idf_tests.PROMPT), "CRASH")
        staged = dict(self.CASE, stages=2)
        self.assertEqual(verdict(idf_tests.PROMPT + line + "PASS\r\n", staged), "PASS")
        self.assertEqual(verdict(idf_tests.PROMPT, staged), "TIMEOUT", "one reset belongs to the test")

    def test_the_lists_name_what_exists(self):
        listed = idf_tests.tomllib.loads((idf_tests.DATA / "apps.toml").read_text())["app"]
        paths = [a["path"] for a in listed]
        self.assertEqual(len(paths), len(set((a["path"], a.get("config"), a.get("board"), tuple(a.get("sdkconfig", []))) for a in listed)))
        for e in idf_tests.tomllib.loads((idf_tests.DATA / "expected.toml").read_text()).get("expected", []):
            self.assertIn(e["app"], paths)
            self.assertTrue(e["tests"] and e["reason"])


class EspHalTests(unittest.TestCase):
    def test_a_frame_of_defmt(self):
        # seven bytes and a bitmap of the zeros among them; then a run of eight up to a zero; a full run
        self.assertEqual(esp_hal_tests.rzcobs(bytes([1, 2, 3, 4, 5, 6, 0b10])), bytes([1, 0, 2, 3, 4, 5, 6]))
        self.assertEqual(esp_hal_tests.rzcobs(bytes(range(1, 9)) + bytes([0x81])), bytes(range(1, 9)) + b"\0")
        self.assertEqual(esp_hal_tests.rzcobs(b"\x07" * 134 + b"\xff"), b"\x07" * 134)

    def test_the_message_of_a_failure(self):
        semihosting = "panicked at src/bin/a.rs:1:2:\nassertion failed\n[emu] semihosting exit 101\n"
        self.assertEqual(esp_hal_tests.message(semihosting, ""), "src/bin/a.rs:1:2: assertion failed")
        self.assertEqual(esp_hal_tests.message(semihosting, "INFO  x\nERROR panicked at 'a: \nb'\nTRACE y\n"), "panicked at 'a: b'")
        self.assertEqual(esp_hal_tests.message("[emu] stopped: core 0 halted\n", ""), "stopped: core 0 halted")

    def test_the_lists_name_what_exists(self):
        load = lambda name: esp_hal_tests.tomllib.loads((esp_hal_tests.DATA / name).read_text())
        chips = [d["id"] for d in load("boards.toml")["device"]]
        self.assertEqual(sorted(chips), ["esp32", "esp32c3", "esp32c5", "esp32c6", "esp32p4", "esp32s3", "esp32s31"])
        for e in load("expected.toml").get("expected", []):
            self.assertLessEqual(set(e), {"binary", "tests", "targets", "reason", "either"})
            self.assertTrue(e["reason"] and e["tests"], e)
            self.assertLessEqual(set(e.get("targets", [])), set(chips), e)
            for pattern in [e["binary"], *e["tests"]]: esp_hal_tests.re.compile(pattern)


class WiringProbe(unittest.TestCase):
    @staticmethod
    def fingerprint(log, chips=None):
        return {"structure": {"i2c": [{"sda": 21, "chips": chips or [["0x34", "axp192"]]}]},
                "episodes": [{"registers_at_start": {}, "registers_at_end": {}, "log": log}]}

    def test_a_difference_shows_where_it_starts_and_once(self):
        old = self.fingerprint([{"step": 0, "do": "build", "set": {"a": 1, "b": 0}}, {"step": 5, "do": "gpio4 high", "set": {"b": 1}}])
        new = self.fingerprint([{"step": 0, "do": "build", "set": {"a": 1, "b": 0}}, {"step": 7, "do": "gpio4 low", "set": {"b": 1}}])
        lines = wiring_probe.differences(old, new, 5)
        # from step 7 on both have b = 1 again
        self.assertEqual(lines, ["  episode 0 step 5 (gpio4 high):", "    b: 1 -> 0"])

    def test_the_same_is_no_difference_and_a_chip_is_structure(self):
        log = [{"step": 0, "do": "build", "set": {"a": 1}}]
        self.assertEqual(wiring_probe.differences(self.fingerprint(log), self.fingerprint(log), 5), [])
        lines = wiring_probe.differences(self.fingerprint(log), self.fingerprint(log, [["0x34", "axp2101"]]), 5)
        self.assertEqual(lines, ['  structure i2c[0].chips[0]: ["0x34", "axp192"] -> ["0x34", "axp2101"]'])


class WiringSources(unittest.TestCase):
    """scripts/wiring_sources.py: what others' board files say, against our wiring."""

    DEVICE = {"id": "x", "chip": {"soc": "esp32s3"}, "wiring": {
        "bus": [{"id": "i2c", "kind": "i2c", "sda": 1, "scl": 2}, {"id": "i2s", "kind": "i2s", "bclk": 3, "ws": 4, "dout": 5, "din": 6},
                {"id": "pdm", "kind": "i2s", "ws": 7, "din": 8}],
        "part": [{"id": "codec", "chip": "es8311", "bus": "i2c", "address": 0x18, "i2s": "i2s", "dout": 5},
                 {"id": "mic", "chip": "spm1423", "i2s": "pdm", "din": 8},
                 {"id": "lcd", "chip": "st7789", "bus": "spi", "dc": 9, "reset": "rst"}],
        "lines": {"rst": {"from": "gpio10", "active": "low"}}}}

    def judged(self, role, value, name=""):
        return wiring_sources.judge(wiring_sources.Fact(role, value, name), wiring_sources.ours(self.DEVICE))[0]

    def test_a_name_gives_its_pin_a_role(self):
        for name, role in {"AUDIO_I2S_GPIO_DOUT": "i2s.dout", "AUDIO_CODEC_I2C_SDA_PIN": "i2c.sda", "DISPLAY_DC_PIN": "lcd.dc", "TFT_CS": "lcd.cs",
                           "TP_PIN_NUM_INT": "touch.int", "CAMERA_PIN_D3": "cam.d3", "Y2_GPIO_NUM": "cam.d0", "SDMMC_CMD": "sd.cmd",
                           "DISPLAY_WIDTH": "", "BSP_CAPS_AUDIO": ""}.items():
            self.assertEqual(wiring_sources.role(name), role, name)

    def test_a_pin_agrees_differs_or_is_not_ours(self):
        self.assertEqual(self.judged("i2s.dout", 5), "agrees")
        self.assertEqual(self.judged("i2s.dout", 6), "differs")
        self.assertEqual(self.judged("lcd.reset", 10), "agrees")
        self.assertEqual(self.judged("i2s.bclk", 7), "agrees", "a PDM microphone's clock is its bus's WS")
        self.assertEqual(self.judged("sd.clk", 40), "not wired")
        self.assertEqual(self.judged("sd.clk", 9), "differs", "the display's D/C cannot be the card's clock")

    def test_an_address_is_the_named_chips_in_seven_bits_or_eight(self):
        self.assertEqual(self.judged("addr", 0x18, "ES8311_ADDR"), "agrees")
        self.assertEqual(self.judged("addr", 0x30, "es8311"), "agrees")
        self.assertEqual(self.judged("addr", 0x19, "es8311"), "differs")
        self.assertEqual(self.judged("addr", 0x51, "pcf85063a"), "not wired")

    def test_a_device_tree_is_read(self):
        text = '/ { i2c0 { compatible = "x,i2c"; pin-sda = <&gpio1 2 0>; ts@38 { compatible = "focaltech,ft5x06"; reg = <0x38>; pin-reset = <&gpio0 18 0>; }; }; };'
        with tempfile.TemporaryDirectory() as d:
            f = pathlib.Path(d) / "a.dts"
            f.write_text(text)
            facts = {(r, v) for r, v, _ in wiring_sources.read_dts([f])}
        self.assertLessEqual({("i2c.sda", 34), ("addr", 0x38), ("touch.reset", 18)}, facts)

    def test_a_touch_panel_s_map_is_read_with_its_function_s_variables(self):
        text = """
class Board {
    void InitializeTouch() {
        uint16_t width = DISPLAY_HEIGHT;
        bool mirror_x = DISPLAY_MIRROR_X ? false : true;
        if (turned) {
            width = DISPLAY_WIDTH;
        }
        esp_lcd_touch_config_t tp_cfg = {
            .x_max = width, .y_max = DISPLAY_WIDTH - 1,
            .flags = { .swap_xy = 1, .mirror_x = mirror_x, .mirror_y = false, },
        };
        esp_lcd_touch_new_i2c_ft5x06(io, &tp_cfg, &tp);
    }
};"""
        macros = {"DISPLAY_WIDTH": "320", "DISPLAY_HEIGHT": "(240)", "DISPLAY_MIRROR_X": "false"}
        self.assertEqual(wiring_sources.touch_maps(text, macros), [("touch.map", "240 319 1 1 0", "ft5x06")])

    def test_a_touch_panel_s_map_agrees_with_the_mount(self):
        look = {"pixels": [320, 240], "touch": [320, 240]}
        portrait = {"size": [240, 320], "mount": {"swap_xy": True, "mirror_x": True}}
        self.assertTrue(wiring_sources.touch_agrees("320 240 0 0 0", {}, look))
        self.assertTrue(wiring_sources.touch_agrees("240 320 1 1 0", portrait, look))
        self.assertFalse(wiring_sources.touch_agrees("240 320 1 0 0", portrait, look))
        self.assertFalse(wiring_sources.touch_agrees("240 320 1 1 0", {}, look))
        self.assertTrue(wiring_sources.touch_agrees("320 240 0 1 1 2", {}, look), "a picture upside down, its touch with it")

    def test_the_extract_and_the_wiring_agree(self):
        errors, counts = wiring_sources.check()
        self.assertEqual(errors, [])
        self.assertGreater(counts["agrees"], 9000)

    def test_a_run_is_read_by_the_soc_s_signal_numbers(self):
        run = {"pins": {"49": {"outputs": [[5, 25], [5, 256]], "inputs": [[6, 25], [56, 25]], "driven": {"10": 3}}}}
        facts = wiring_firmware.routed(run, "esp32s3", json.loads(wiring_firmware.SIGNALS.read_text()))
        self.assertEqual({(f.role, f.value) for f in facts}, {("i2s.dout", 5), ("i2s.din", 6), ("driven", 10)})

    def test_a_codec_s_supply_is_the_regulator_its_pin_leads_to(self):
        """The ESP32-S3-ePaper-3.97's net list: AVDD through R44 on ALDO2, whose label stands beside
        ALDO1's pin on the page; the amplifier's option on ALDO1 is no supply of the codec."""
        nets = {"AUDIO_VCC": ["UP1-19", "R44-1"], "NetR44_2": ["R44-2", "U8-11"], "AUDIOCTR_VCC": ["UP1-18", "R74-1"], "NetR74_2": ["R74-2", "U9-1"],
                "VCC3V3": ["UP1-21", "U8-3", "U8-4"]}
        comps = {"UP1": [f"UP1-{i}" for i in range(1, 42)], "U8": [f"U8-{i}" for i in range(1, 22)], "U9": ["U9-1"], "R44": ["R44-1", "R44-2"], "R74": ["R74-1", "R74-2"]}
        labels = {"UP1-18": "Audio_VCC", "UP1-19": "ALDO2", "UP1-16": "ALDO3", "UP1-15": "ALDO4", "UP1-14": "BLDO2", "U8-7": "ASDOUT", "U8-9": "DSDIN", "U8-11": "AVDD"}
        facts = wiring_sources.rails(nets, comps, labels)
        self.assertEqual(facts, [("rail", "es8311.avdd aldo2", "U8-11 - R44 - UP1-19 (AUDIO_VCC)")])
        ours = lambda **kw: wiring_sources.ours({"wiring": {"part": [{"id": "codec", "chip": "es8311", **kw}]}})
        self.assertEqual(wiring_sources.judge(facts[0], ours(analog_supply="pmic.aldo2")), ("agrees", "es8311.avdd aldo2"))
        self.assertEqual(wiring_sources.judge(facts[0], ours(analog_supply="pmic.aldo1")), ("differs", "es8311.avdd aldo1"))
        self.assertEqual(wiring_sources.judge(facts[0], ours())[0], "differs")

    def test_a_board_manager_s_touch_flags_set_in_c_count(self):
        with tempfile.TemporaryDirectory() as d:
            y, c = pathlib.Path(d, "board_devices.yaml"), pathlib.Path(d, "setup_device.c")
            y.write_text("devices:\n  - name: lcd_touch\n    chip: cst9217\n    type: lcd_touch\n    config:\n      touch_config: {x_max: 480, y_max: 480}\n")
            c.write_text("    touch_cfg.flags.swap_xy = 1;\n    touch_cfg.flags.mirror_y = 1;\n")
            maps = lambda *f: [v for r, v, _ in wiring_sources.read_board_manager(f) if r == "touch.map"]
            self.assertEqual((maps(y), maps(y, c)), (["480 480 0 0 0"], ["480 480 1 0 1"]))



if __name__ == "__main__":
    unittest.main()
