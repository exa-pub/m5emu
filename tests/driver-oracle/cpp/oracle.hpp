// The chip models as the reference drivers see them: an I2C bus with an emulated clock, and the
// checks. The models are behind the C interface of ../src/lib.rs.
#pragma once
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <string>
#include <vector>

extern "C" {
struct Chip; struct Glass;
Chip *chip_new(const char *name, uint16_t w, uint16_t h);
void chip_free(Chip *);
bool chip_start(Chip *, bool read);
bool chip_write(Chip *, uint8_t);
uint8_t chip_read(Chip *);
void chip_stop(Chip *);
void chip_advance(Chip *, uint64_t now_ns);
void chip_set(Chip *, const char *key, double);
double chip_get(Chip *, const char *key);
void chip_touch(Chip *, size_t id, uint16_t x, uint16_t y, bool down);
Glass *panel_new(const char *name);
void panel_dc(Glass *, bool);
void panel_deselect(Glass *);
void panel_write(Glass *, const uint8_t *, size_t bits);
void panel_read(Glass *, uint8_t *, size_t bits);
void panel_rgb(Glass *, uint32_t w, uint32_t h, const uint8_t *);
void panel_reset(Glass *);
void panel_advance(Glass *, uint64_t now_ns);
int panel_busy(Glass *);
const uint16_t *panel_frame(Glass *, uint32_t *w, uint32_t *h);
char *panel_report(Glass *);
}

namespace oracle {

/// One I2C bus and the emulated time: nine clocks a byte at 400 kHz, and the drivers' delays.
struct Bus {
    struct Slot { uint8_t addr; Chip *chip; };
    std::vector<Slot> slots;
    uint64_t now = 1000000;
    Chip *add(uint8_t addr, const char *name, uint16_t w = 0, uint16_t h = 0) {
        Chip *c = chip_new(name, w, h);
        slots.push_back({addr, c});
        chip_advance(c, now);
        return c;
    }
    void clear() { for (auto &s : slots) chip_free(s.chip); slots.clear(); }
    void pass(uint64_t ns) { now += ns; for (auto &s : slots) chip_advance(s.chip, now); }
    void ms(uint64_t n) { for (uint64_t i = 0; i < n; i++) pass(1000000); }
    Chip *at(uint8_t addr) { for (auto &s : slots) if (s.addr == addr) return s.chip; return nullptr; }

    /// ORACLE_TRACE=1 prints the bytes.
    void trace(char dir, uint8_t addr, const uint8_t *d, size_t n) {
        static const bool on = getenv("ORACLE_TRACE") != nullptr;
        if (!on) return;
        printf("  %8.3f ms %02x %c", now / 1e6, addr, dir);
        for (size_t i = 0; i < n && i < 24; i++) printf(" %02x", d[i]);
        printf("\n");
    }

    /// Start, address, bytes; the stop unless `hold` (a repeated start follows).
    bool write(uint8_t addr, const uint8_t *d, size_t n, bool hold = false) {
        pass(22500);
        Chip *c = at(addr);
        if (!c || !chip_start(c, false)) { if (c) chip_stop(c); return false; }
        bool ok = true;
        for (size_t i = 0; i < n; i++) { pass(22500); ok = chip_write(c, d[i]) && ok; }
        if (!hold) chip_stop(c);
        trace(ok ? 'w' : 'n', addr, d, n);
        return ok;
    }
    bool read(uint8_t addr, uint8_t *d, size_t n) {
        pass(22500);
        Chip *c = at(addr);
        if (!c || !chip_start(c, true)) { if (c) chip_stop(c); memset(d, 0xff, n); return false; }
        for (size_t i = 0; i < n; i++) { pass(22500); d[i] = chip_read(c); }
        chip_stop(c);
        trace('r', addr, d, n);
        return true;
    }
    bool write_read(uint8_t addr, const uint8_t *w, size_t wn, uint8_t *r, size_t rn, bool stop_between = false) {
        return write(addr, w, wn, !stop_between) && read(addr, r, rn);
    }
    bool write_reg(uint8_t addr, uint8_t reg, const uint8_t *d, size_t n) {
        std::vector<uint8_t> b(1, reg);
        b.insert(b.end(), d, d + n);
        return write(addr, b.data(), b.size());
    }
    bool read_reg(uint8_t addr, uint8_t reg, uint8_t *d, size_t n) { return write_read(addr, &reg, 1, d, n); }
    uint8_t reg(uint8_t addr, uint8_t r) { uint8_t v = 0; read_reg(addr, r, &v, 1); return v; }
    void set_reg(uint8_t addr, uint8_t r, uint8_t v) { write_reg(addr, r, &v, 1); }
};

inline Bus bus;
inline int unbuffered = setvbuf(stdout, nullptr, _IOLBF, 0);
inline int checks = 0, failures = 0;
inline std::string group;

inline void begin(const char *what) { group = what; bus.clear(); }
inline bool report(bool ok, const char *file, int line, const std::string &what) {
    checks++;
    static int at, times;
    times = ok ? times : line == at ? times + 1 : 1;
    if (!ok) at = line;
    // a loop that fails shows its first few
    if (!ok && ++failures && times <= 6) { printf("\nFAIL %s:%d [%s] %s\n", strrchr(file, 0x2f) ? strrchr(file, 0x2f) + 1 : file, line, group.c_str(), what.c_str()); }
    return ok;
}
inline std::string num(double v) { char b[40]; snprintf(b, sizeof b, "%.6g", v); return b; }
/// The end of a program: what was checked, and the exit status.
inline int finish(const char *program) {
    printf("%s: %d checks, %d failed\n", program, checks, failures);
    return failures != 0;
}
}  // namespace oracle

/// A statement about the model holds.
#define CHECK(cond) oracle::report((cond), __FILE__, __LINE__, #cond)
/// `got` (the driver's word) is `want` (the world's, or the driver's own request).
#define SAME(got, want) do { double g_ = (double)(got), w_ = (double)(want); oracle::report(g_ == w_, __FILE__, __LINE__, std::string(#got) + " = " + oracle::num(g_) + ", want " + #want + " = " + oracle::num(w_)); } while (0)
#define NEAR(got, want, tol) do { double g_ = (double)(got), w_ = (double)(want); oracle::report(std::fabs(g_ - w_) <= (tol), __FILE__, __LINE__, std::string(#got) + " = " + oracle::num(g_) + ", want " + #want + " = " + oracle::num(w_) + " +- " + oracle::num(tol)); } while (0)
/// The same with the values of the loop in the message.
#define SAME_AT(at, got, want) do { double g_ = (double)(got), w_ = (double)(want); oracle::report(g_ == w_, __FILE__, __LINE__, std::string(at) + ": " + #got + " = " + oracle::num(g_) + ", want " + oracle::num(w_)); } while (0)
#define NEAR_AT(at, got, want, tol) do { double g_ = (double)(got), w_ = (double)(want); oracle::report(std::fabs(g_ - w_) <= (tol), __FILE__, __LINE__, std::string(at) + ": " + #got + " = " + oracle::num(g_) + ", want " + oracle::num(w_) + " +- " + oracle::num(tol)); } while (0)

/// The clock behind shim/freertos.
extern "C" {
void oracle_delay_us(uint32_t us) { for (; us >= 1000; us -= 1000) oracle::bus.pass(1000000); oracle::bus.pass(us * 1000ull); }
uint64_t oracle_time_us(void) { return oracle::bus.now / 1000; }
}
