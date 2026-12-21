// M5Unified's chip classes against the models: the IMUs in the units the library converts to,
// the clocks over month and leap boundaries with their alarm and timer, the power parts.
// include: shim shim/m5 M5Unified/src
// flags: -DESP_PLATFORM -DM5UNIFIED_IMPLEMENTATION
#include "oracle.hpp"
#include "utility/I2C_Class.hpp"
using oracle::bus;

// the library's I2C layer (utility/I2C_Class.inl) on the emulated bus
namespace m5 {
I2C_Class In_I2C, Ex_I2C;
bool I2C_Class::begin() { return true; }
static uint8_t cur;
bool I2C_Class::start(uint8_t a, bool read, uint32_t) const { cur = a; Chip *c = bus.at(a); bus.pass(22500); if (c && chip_start(c, read)) return true; if (c) chip_stop(c); return false; }
bool I2C_Class::restart(uint8_t a, bool read, uint32_t f) const { return start(a, read, f); }
bool I2C_Class::stop() const { if (Chip *c = bus.at(cur)) chip_stop(c); return true; }
bool I2C_Class::write(uint8_t d) const { return write(&d, 1); }
bool I2C_Class::write(const uint8_t *d, size_t n) const { bool ok = true; for (size_t i = 0; i < n; i++) { bus.pass(22500); ok = chip_write(bus.at(cur), d[i]) && ok; } return ok; }
bool I2C_Class::read(uint8_t *d, size_t n, bool) const { for (size_t i = 0; i < n; i++) { bus.pass(22500); d[i] = chip_read(bus.at(cur)); } return true; }
bool I2C_Class::writeRegister(uint8_t a, uint8_t r, const uint8_t *d, size_t n, uint32_t) const { return bus.write_reg(a, r, d, n); }
bool I2C_Class::readRegister(uint8_t a, uint8_t r, uint8_t *d, size_t n, uint32_t) const { return bus.read_reg(a, r, d, n); }
bool I2C_Class::writeRegister8(uint8_t a, uint8_t r, uint8_t d, uint32_t) const { return bus.write_reg(a, r, &d, 1); }
uint8_t I2C_Class::readRegister8(uint8_t a, uint8_t r, uint32_t) const { uint8_t v; return bus.read_reg(a, r, &v, 1) ? v : 0; }
bool I2C_Class::bitOn(uint8_t a, uint8_t r, uint8_t d, uint32_t f) const { return writeRegister8(a, r, readRegister8(a, r, f) | d, f); }
bool I2C_Class::bitOff(uint8_t a, uint8_t r, uint8_t d, uint32_t f) const { return writeRegister8(a, r, readRegister8(a, r, f) & ~d, f); }
bool I2C_Class::scanID(uint8_t a, uint32_t f) const { return start(a, false, f) && stop(); }
bool I2C_Device::writeRegister8Array(const uint8_t *d, size_t n) const { for (size_t i = 0; i < n; i += 2) if (!_i2c->writeRegister8(_addr, d[i], d[i + 1], _freq)) return false; return true; }
}  // namespace m5

#define M5_LOGW(fmt, ...) printf("  W " fmt "\n", ##__VA_ARGS__)
#include "utility/imu/IMU_Base.inl"
#include "utility/imu/BMI270_Class.inl"
#include "utility/imu/BMM150_Class.inl"
#include "utility/imu/LSM6DS3TRC_Class.inl"
#include "utility/imu/MPU6886_Class.inl"
#include "utility/rtc/RTC_Base.inl"
#include "utility/rtc/PCF8563_Class.inl"
#include "utility/rtc/RX8130_Class.inl"
#include "utility/power/AXP192_Class.inl"
#include "utility/power/AXP2101_Class.inl"
#include "utility/power/BQ27220_Class.inl"
#include "utility/power/INA226_Class.inl"
#include "utility/power/INA3221_Class.inl"
#include "utility/power/IP5306_Class.inl"
#include "utility/power/M5PM1_Class.inl"
#include "utility/M5IOE1_Class.inl"
#include "utility/PI4IOE5V6408_Class.inl"

// --------------------------------------------------------------------- motion
static void imu(m5::IMU_Base &d, Chip *c, int want, Chip *field = nullptr) {
    int spec = d.begin(&m5::In_I2C);
    SAME(spec, want);
    if (!spec) return;
    m5::IMU_Base::imu_convert_param_t p;
    d.getConvertParam(&p);
    const char *a[] = {"ax", "ay", "az"}, *g[] = {"gx", "gy", "gz"}, *m[] = {"mx", "my", "mz"};
    float poses[][3] = {{0, 0, 1}, {1, 0, 0}, {0, -1, 0}, {0.5f, -0.5f, 0.7f}, {-1.9f, 1.9f, -1.9f}};
    for (auto &pose : poses) {
        for (int i = 0; i < 3; i++) { chip_set(c, a[i], pose[i]); chip_set(c, g[i], pose[i] * 200); if (field) chip_set(field, m[i], pose[i] * 50); }
        bus.ms(200);
        m5::IMU_Base::imu_raw_data_t r;
        int got = d.getImuRawData(&r);
        bus.ms(200);
        got |= d.getImuRawData(&r);
        SAME(got & 3, want & 3);
        for (int i = 0; i < 3; i++) {
            NEAR_AT(a[i], r.accel.value[i] * p.accel_res, pose[i], 0.01);
            if (want & 2) NEAR_AT(g[i], r.gyro.value[i] * p.gyro_res, pose[i] * 200, 0.5);
            if (want & 4) NEAR_AT(m[i], r.mag.value[i] * p.mag_res * 0.1, pose[i] * 50, 1);   // the library gives mG
        }
    }
    chip_set(c, "temperature", 41); bus.ms(200);
    int16_t t;
    if (d.getTempAdc(&t)) NEAR(t * p.temp_res + p.temp_offset, 41, 0.6);
}

static void motion() {
    oracle::begin("mpu6886");
    { Chip *c = bus.add(0x68, "mpu6886"); m5::MPU6886_Class d; imu(d, c, 3); }
    oracle::begin("lsm6ds3tr_c");
    { Chip *c = bus.add(0x6a, "lsm6ds3tr_c"); m5::LSM6DS3TRC_Class d; imu(d, c, 3); }
    oracle::begin("bmi270");
    { Chip *c = bus.add(0x68, "bmi270"); m5::BMI270_Class d(0x68); imu(d, c, 3); }
    oracle::begin("bmi270+bmm150");
    { Chip *c = bus.add(0x68, "bmi270+bmm150"); m5::BMI270_Class d(0x68); imu(d, c, 7, c); }
}

// --------------------------------------------------------------------- clocks
static int64_t unix_of(int y, int m, int d, int h, int mi, int s) { struct tm t = {}; t.tm_year = y - 1900; t.tm_mon = m - 1; t.tm_mday = d; t.tm_hour = h; t.tm_min = mi; t.tm_sec = s; return timegm(&t); }

static void rtc(m5::RTC_Base &d, Chip *c) {
    CHECK(d.begin(&m5::In_I2C));
    // one second before the next month, over leap years, and before the next year
    int from[][3] = {{2024, 2, 28}, {2024, 2, 29}, {2025, 2, 28}, {2026, 4, 30}, {2026, 12, 31}, {2028, 2, 28}, {2099, 12, 30}};
    for (auto &x : from) {
        int64_t u = unix_of(x[0], x[1], x[2], 23, 59, 58);
        time_t tt = u; struct tm t; gmtime_r(&tt, &t);
        m5::rtc_date_t date(t); m5::rtc_time_t time(t);
        CHECK(d.setDateTime(&date, &time));
        SAME(chip_get(c, "unix"), u);
        for (int s : {0, 3, 86400}) {
            time_t after = u + s; gmtime_r(&after, &t);
            for (int i = 0; i < (s == 86400 ? 86397 : s); i++) bus.pass(1000000000ull);
            m5::rtc_date_t rd; m5::rtc_time_t rt;
            CHECK(d.getDateTime(&rd, &rt));
            SAME(rd.year, t.tm_year + 1900); SAME(rd.month, t.tm_mon + 1); SAME(rd.date, t.tm_mday); SAME(rd.weekDay, t.tm_wday);
            SAME(rt.hours, t.tm_hour); SAME(rt.minutes, t.tm_min); SAME(rt.seconds, t.tm_sec);
        }
    }
    CHECK(!d.getVoltLow());
    // an alarm at a time of day, and at a date
    m5::rtc_date_t date(2026, 2, 28, 6); m5::rtc_time_t time(23, 58, 30);
    d.setDateTime(&date, &time);
    m5::rtc_time_t at(0, 1, 0);
    SAME(chip_get(c, "int_low"), 0);
    CHECK(d.setAlarmIRQ(nullptr, &at));
    CHECK(!d.getIRQstatus());
    for (int i = 0; i < 149; i++) bus.pass(1000000000ull);
    CHECK(!d.getIRQstatus()); SAME(chip_get(c, "int_low"), 0);
    for (int i = 0; i < 3; i++) bus.pass(1000000000ull);
    CHECK(d.getIRQstatus()); SAME(chip_get(c, "int_low"), 1);
    d.clearIRQ(); CHECK(!d.getIRQstatus()); SAME(chip_get(c, "int_low"), 0);
    m5::rtc_date_t day(-1, -1, 3); m5::rtc_time_t eight(8, 0, -1);
    CHECK(d.setAlarmIRQ(&day, &eight));
    for (int i = 0; i < 2 * 86400 + 7 * 3600 + 57 * 60 + 40; i++) bus.pass(1000000000ull);   // from 00:01:02 on the 1st
    CHECK(!d.getIRQstatus());
    for (int i = 0; i < 100; i++) bus.pass(1000000000ull);
    CHECK(d.getIRQstatus()); SAME(chip_get(c, "int_low"), 1);
    CHECK(d.disableIRQ()); SAME(chip_get(c, "int_low"), 0);
    // the countdown timer, in the periods the library picks
    for (uint32_t ms : {1000u, 10000u, 200000u, 600000u}) {
        uint32_t applied = 0;
        CHECK(d.setTimerIRQ(ms, &applied));
        NEAR(applied, ms, ms * 0.02);
        bus.ms(1);
        for (uint32_t t = 0; t < applied * 0.9; t += 100) bus.pass(100000000ull);
        CHECK(!d.getIRQstatus());
        for (uint32_t t = 0; t < applied * 0.15 + 1000; t += 100) bus.pass(100000000ull);
        CHECK(d.getIRQstatus()); SAME(chip_get(c, "int_low"), 1);
        d.disableIRQ();
    }
}

static void clocks() {
    oracle::begin("bm8563");
    { Chip *c = bus.add(0x51, "bm8563"); m5::PCF8563_Class d; rtc(d, c); }
    oracle::begin("rx8130ce");
    { Chip *c = bus.add(0x32, "rx8130ce"); m5::RX8130_Class d; rtc(d, c); }
}

// --------------------------------------------------------------------- power
static void power() {
    oracle::begin("axp192 (M5Unified)");
    {
        Chip *c = bus.add(0x34, "axp192");
        m5::AXP192_Class d;
        CHECK(d.begin());
        d.setAdcState(true);
        d.setLDO2(3000); SAME(chip_get(c, "ldo2"), 3000); d.setLDO2(-1); SAME(chip_get(c, "ldo2"), 0);
        d.setLDO3(2000); SAME(chip_get(c, "ldo3"), 2000);
        d.setDCDC1(3350); SAME(chip_get(c, "dcdc1"), 3350); d.setDCDC3(2800); SAME(chip_get(c, "dcdc3"), 2800);
        d.setLDO0(3300); SAME(chip_get(c, "ldoio0"), 3300);
        d.setGPIO1(false); SAME(chip_get(c, "gpio1"), 0); d.setGPIO4(false); SAME(chip_get(c, "gpio4"), 0); d.setGPIO4(true); SAME(chip_get(c, "gpio4"), 1);
        d.setEXTEN(true); SAME(chip_get(c, "exten"), 1); CHECK(d.getEXTEN()); d.setEXTEN(false); SAME(chip_get(c, "exten"), 0);
        chip_set(c, "level", 0.6); chip_set(c, "usb", 0); chip_set(c, "load_ma", 120); chip_set(c, "temperature", 41); bus.ms(1);
        NEAR(d.getBatteryVoltage() * 1000, chip_get(c, "battery_mv"), 2);
        NEAR(d.getBatteryDischargeCurrent(), 120, 1); SAME(d.getBatteryChargeCurrent(), 0);
        NEAR(d.getInternalTemperature(), 41, 0.2); NEAR(d.getAPSVoltage() * 1000, chip_get(c, "battery_mv"), 60);
        CHECK(!d.isCharging()); CHECK(!d.isACIN());
        chip_set(c, "usb", 1); d.setBatteryCharge(true); bus.ms(1);
        CHECK(d.isACIN()); CHECK(!d.isVBUS()); CHECK(d.isCharging()); NEAR(d.getACINVoltage(), 5, 0.1);
        uint16_t applied = 0;
        CHECK(d.setChargeCurrent(360, &applied)); NEAR(chip_get(c, "charge_ma"), applied, 0.5); NEAR(d.getBatteryChargeCurrent(), applied, 1);
        d.powerOff(); SAME(chip_get(c, "powered"), 0);
    }
    oracle::begin("axp2101 (M5Unified)");
    {
        Chip *c = bus.add(0x34, "axp2101");
        m5::AXP2101_Class d;
        CHECK(d.begin());
        d.setALDO1(1800); SAME(chip_get(c, "aldo1"), 1800); d.setALDO4(3300); SAME(chip_get(c, "aldo4"), 3300); d.setBLDO1(2500); SAME(chip_get(c, "bldo1"), 2500);
        d.setBLDO2(-1); SAME(chip_get(c, "bldo2"), 0); d.setDLDO1(3300); SAME(chip_get(c, "dldo1"), 3300);
        CHECK(d.getALDO1Enabled()); CHECK(!d.getBLDO2Enabled());
        d.setAdcState(true);
        chip_set(c, "level", 0.6); chip_set(c, "temperature", 41); chip_set(c, "usb", 1); bus.ms(1);
        CHECK(d.isVBUS()); CHECK(d.isCharging()); CHECK(d.getBatState());
        NEAR(d.getBatteryVoltage() * 1000, chip_get(c, "battery_mv"), 2); NEAR(d.getVBUSVoltage(), 5, 0.2); NEAR(d.getInternalTemperature(), 41, 0.2);
        int level = d.getBatteryLevel(); SAME(level, 60);
        chip_set(c, "key", 1); bus.ms(100); chip_set(c, "key", 0); bus.ms(1);
        SAME(d.getPekPress(), 2); SAME(d.getPekPress(), 0);   // 2 = a click, cleared by the read
        chip_set(c, "key", 1); bus.ms(2000); SAME(d.getPekPress(), 1); chip_set(c, "key", 0);
        chip_set(c, "usb", 0); bus.ms(1); CHECK(!d.isVBUS()); CHECK(!d.isCharging());
        d.powerOff(); SAME(chip_get(c, "powered"), 0);
    }
    oracle::begin("ip5306");
    {
        Chip *c = bus.add(0x75, "ip5306");
        m5::IP5306_Class d;
        CHECK(d.begin());
        chip_set(c, "usb", 1); chip_set(c, "level", 0.4); d.setBatteryCharge(true); bus.ms(1);   // two of the four LEDs
        CHECK(d.isCharging()); bool full = true; d.readChargeFull(&full); CHECK(!full);
        int level = d.getBatteryLevel(); SAME(level, 50);
        chip_set(c, "level", 1); bus.ms(1); d.readChargeFull(&full); CHECK(full);
        level = d.getBatteryLevel(); SAME(level, 100);
        chip_set(c, "level", 0.5); chip_set(c, "usb", 0); bus.ms(1); CHECK(!d.isCharging());
        chip_set(c, "usb", 1); d.setBatteryCharge(false); bus.ms(1); CHECK(!d.isCharging());
    }
    oracle::begin("ina226");
    {
        Chip *c = bus.add(0x41, "ina226");
        m5::INA226_Class d(0x41);
        CHECK(d.begin());
        m5::INA226_Class::config_t cfg; cfg.shunt_res = 0.02f; cfg.max_expected_current = 2.0f;
        d.config(cfg);
        chip_set(c, "mv", 4012); chip_set(c, "shunt_uv", 0.350 * 20000); bus.ms(20);   // 350 mA over 20 mOhm
        NEAR(d.getBusVoltage(), 4.012, 0.002); NEAR(d.getShuntVoltage(), 0.007, 0.00001); NEAR(d.getShuntCurrent(), 0.350, 0.001); NEAR(d.getPower(), 4.012 * 0.350, 0.01);
        chip_set(c, "shunt_uv", -0.350 * 20000); bus.ms(20); NEAR(d.getShuntCurrent(), -0.350, 0.001);
    }
    oracle::begin("ina3221");
    {
        Chip *c = bus.add(0x40, "ina3221");
        m5::INA3221_Class d(0x40);
        CHECK(d.begin());
        for (int ch = 0; ch < 3; ch++) {
            std::string n = std::to_string(ch);
            d.setShuntRes(ch, 10);
            chip_set(c, ("mv" + n).c_str(), 4000 + 1000 * ch); chip_set(c, ("shunt_uv" + n).c_str(), (ch - 1) * 5000);
            bus.ms(20);
            NEAR(d.getBusMilliVoltage(ch), 4000 + 1000 * ch, 8); NEAR(d.getShuntVoltage(ch), (ch - 1) * 5, 0.05);   // mV
            NEAR(d.getCurrent(ch), (ch - 1) * 0.5, 0.01);
        }
    }
    oracle::begin("bq27220 (M5Unified)");
    {
        Chip *c = bus.add(0x55, "bq27220");
        m5::BQ27220_Class d;
        CHECK(d.begin());
        chip_set(c, "level", 0.5); chip_set(c, "usb", 0); chip_set(c, "load_ma", 200); bus.ms(2000);
        NEAR(d.getVoltage_mV(), chip_get(c, "battery_mv"), 2);
        NEAR(d.getCurrent_mA(), -200, 2);
    }
}

template <class T> static void expander(T &d, Chip *c) {
    CHECK(d.begin());
    for (int p = 0; p < 8; p++) {
        std::string out = "out" + std::to_string(p), in = "in" + std::to_string(p);
        d.setHighImpedance(p, false); d.setDirection(p, true);
        d.digitalWrite(p, true); SAME_AT(out, chip_get(c, out.c_str()), 1); CHECK(d.getWriteValue(p));
        d.digitalWrite(p, false); SAME_AT(out, chip_get(c, out.c_str()), 0); CHECK(!d.getWriteValue(p));
        d.setDirection(p, false); SAME_AT(out + " as an input", chip_get(c, out.c_str()), -1);
        chip_set(c, in.c_str(), 1); CHECK(d.digitalRead(p));
        chip_set(c, in.c_str(), 0); CHECK(!d.digitalRead(p));
    }
}
static void m5pm1() {
    oracle::begin("m5pm1");
    Chip *c = bus.add(0x6e, "m5pm1");
    using P = m5::M5PM1_Class;
    P d;
    CHECK(d.begin());
    for (int n = 0; n < 5; n++) {
        auto pin = (P::gpio_t)n; std::string out = "out" + std::to_string(n), in = "in" + std::to_string(n);
        CHECK(d.setGPIOFunction(pin, P::gpio)); CHECK(d.setGPIODrive(pin, P::push_pull)); CHECK(d.setGPIOMode(pin, P::output));
        CHECK(d.setGPIOOutput(pin, true)); SAME_AT(out, chip_get(c, out.c_str()), 1); CHECK(d.getGPIOOutputLatch(pin));
        CHECK(d.setGPIOOutput(pin, false)); SAME_AT(out, chip_get(c, out.c_str()), 0); CHECK(!d.getGPIOInput(pin));
        CHECK(d.setGPIOMode(pin, P::input)); SAME_AT(out + " as an input", chip_get(c, out.c_str()), -1);
        chip_set(c, in.c_str(), 1); CHECK(d.getGPIOInput(pin)); chip_set(c, in.c_str(), 0); CHECK(!d.getGPIOInput(pin));
    }
    bool on = false; CHECK(d.getBatteryCharge(&on)); CHECK(on);   // the manual's reset value 17h
    CHECK(d.setBatteryCharge(false)); d.getBatteryCharge(&on); CHECK(!on);
    uint16_t mv = 0; CHECK(d.getBatteryVoltage(&mv)); SAME(mv, 4100);
}
static void expanders() {
    m5pm1();
    oracle::begin("pi4ioe5v6408");
    { Chip *c = bus.add(0x43, "pi4ioe5v6408"); m5::PI4IOE5V6408_Class d(0x43); expander(d, c); }
    oracle::begin("m5ioe1");
    { Chip *c = bus.add(0x6f, "m5ioe1"); m5::M5IOE1_Class d(0x6f); expander(d, c); }
}

int main() {
    motion();
    clocks();
    power();
    expanders();
    return oracle::finish("m5unified");
}
