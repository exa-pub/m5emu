// SensorLib's drivers of the sensors, clocks, expanders and gauge against the models.
// flags: -DINPUT=0 -DOUTPUT=1 -DHIGH=1 -DLOW=0 -DRISING=1 -DFALLING=2 -DINPUT_PULLUP=5
// include: SensorLib/src
// sources: SensorLib/src/platform/SensorCommStatic.cpp SensorLib/src/sensor/imu/qmi8658/SensorQMI8658.cpp
#include "oracle.hpp"
#include "sensor/imu/qmi8658/SensorQMI8658.hpp"
#include "sensor/light_sensor/SensorLTR553.hpp"
#include <sys/time.h>
#include <time.h>
#define timezone struct timezone   // a variable in glibc
#include "time/pcf85063/SensorPCF85063.hpp"
#include "time/pcf8563/SensorPCF8563.hpp"
#include "expander/IoExpanderXL9555.hpp"
#include "expander/IoExpanderAW9523.hpp"
#include "gauge/ti/GaugeBQ27220.hpp"
#include "sensorlib_hal.hpp"
using oracle::bus;
static const float G = 9.80665f;

static void set3(Chip *c, char kind, float x, float y, float z) {
    char k[3] = {kind, 'x', 0};
    chip_set(c, k, x); k[1] = 'y'; chip_set(c, k, y); k[1] = 'z'; chip_set(c, k, z);
}

static void qmi8658() {
    oracle::begin("qmi8658");
    Chip *c = bus.add(0x6b, "qmi8658");
    SensorQMI8658 q;
    if (!CHECK(q.begin(COMM_I2C, sl_i2c, sl_hal, 0x6b))) return;
    CHECK(q.isPresent());
    AccelFullScaleRange ar[] = {AccelFullScaleRange::FS_2G, AccelFullScaleRange::FS_4G, AccelFullScaleRange::FS_8G, AccelFullScaleRange::FS_16G};
    for (int i = 0; i < 4; i++) {
        CHECK(q.configAccel(ar[i], 250.0f)); CHECK(q.enableAccel());
        set3(c, 'a', 1, -0.5f, 0.25f); bus.ms(50);
        AccelerometerData d; CHECK(q.readAccel(d));
        NEAR(d.mps2.x, G, 0.01 * G); NEAR(d.mps2.y, -0.5 * G, 0.01 * G); NEAR(d.mps2.z, 0.25 * G, 0.01 * G);
    }
    GyroFullScaleRange gr[] = {GyroFullScaleRange::FS_125_DPS, GyroFullScaleRange::FS_250_DPS, GyroFullScaleRange::FS_500_DPS, GyroFullScaleRange::FS_1000_DPS};
    for (int i = 0; i < 4; i++) {
        CHECK(q.configGyro(gr[i], 448.4f)); CHECK(q.enableGyro());
        set3(c, 'g', 100, -50, 25); bus.ms(50);
        GyroscopeData d; CHECK(q.readGyro(d));
        NEAR(d.dps.x, 100, 0.5); NEAR(d.dps.y, -50, 0.5); NEAR(d.dps.z, 25, 0.5);
    }
    chip_set(c, "temperature", 41); bus.ms(20); NEAR(q.getTemperature(), 41, 0.2);
    // data ready at the output data rate: 224.2 Hz with the gyroscope on
    q.configGyro(GyroFullScaleRange::FS_500_DPS, 224.0f); q.configAccel(AccelFullScaleRange::FS_4G, 250.0f); q.enableAccel(); q.enableGyro(); bus.ms(20);
    int n = 0; AccelerometerData a; GyroscopeData g;
    q.readAccel(a); q.readGyro(g);
    uint64_t t0 = bus.now;
    while (bus.now < t0 + 1000000000ull) { if (q.isDataReady()) { q.readAccel(a); q.readGyro(g); n++; } bus.pass(200000); }
    NEAR(n, 224, 12);
    // the FIFO: 16 samples of each, all the pose
    set3(c, 'a', 0, 0, 1); set3(c, 'g', 10, 20, 30);
    CHECK(q.configFifo(SensorQMI8658::FifoMode::FIFO, SensorQMI8658::FifoSamples::SAMPLES_16, 16));
    bus.ms(200);
    AccelerometerData fa[128]; GyroscopeData fg[128];
    int got = q.readFromFifo(fa, 128, fg, 128);
    CHECK(got >= 16);
    for (int i = 0; i < got && i < 16; i++) { NEAR(fa[i].mps2.z, G, 0.01 * G); NEAR(fa[i].mps2.x, 0, 0.01 * G); NEAR(fg[i].dps.x, 10, 0.5); NEAR(fg[i].dps.z, 30, 0.5); }
    q.configFifo(SensorQMI8658::FifoMode::BYPASS);
    CHECK(q.selfTestAccel()); CHECK(q.selfTestGyro());
    CHECK(q.reset());
}

static int64_t unix_of(RTC_DateTime d) { struct tm t = {}; t.tm_year = d.getYear() - 1900; t.tm_mon = d.getMonth() - 1; t.tm_mday = d.getDay(); t.tm_hour = d.getHour(); t.tm_min = d.getMinute(); t.tm_sec = d.getSecond(); return timegm(&t); }

template <class R> static void rtc(R &r, Chip *c, bool seconds_alarm) {
    int from[][3] = {{2024, 2, 28}, {2024, 2, 29}, {2025, 2, 28}, {2026, 4, 30}, {2026, 12, 31}, {2099, 12, 30}};
    for (auto &x : from) {
        RTC_DateTime dt(x[0], x[1], x[2], 23, 59, 58);
        int64_t u = unix_of(dt);
        r.setDateTime(dt); SAME(chip_get(c, "unix"), u);
        for (int s : {0, 3}) {
            for (int i = 0; i < s; i++) bus.pass(1000000000ull);
            RTC_DateTime n = r.getDateTime();
            SAME(unix_of(n), u + s);
            time_t t = u + s; SAME(n.getWeek(), gmtime(&t)->tm_wday);
        }
    }
    CHECK(r.isClockIntegrityGuaranteed());
    r.setDateTime(RTC_DateTime(2026, 2, 28, 23, 58, 30));
    r.setAlarmByMinutes(1); r.enableAlarm();
    for (int i = 0; i < 148; i++) bus.pass(1000000000ull);
    CHECK(!r.isAlarmActive()); SAME(chip_get(c, "int_low"), 0);
    for (int i = 0; i < 4; i++) bus.pass(1000000000ull);
    CHECK(r.isAlarmActive()); SAME(chip_get(c, "int_low"), 1);
    r.resetAlarm(); CHECK(!r.isAlarmActive()); SAME(chip_get(c, "int_low"), 0);
    r.setAlarmByHours(2); r.enableAlarm();
    for (int i = 0; i < 3600 * 2 - 70; i++) bus.pass(1000000000ull);
    CHECK(!r.isAlarmActive());
    for (int i = 0; i < 20; i++) bus.pass(1000000000ull);
    CHECK(r.isAlarmActive());
    r.disableAlarm(); r.resetAlarm(); SAME(chip_get(c, "int_low"), 0);
    if constexpr (requires { r.stop(); }) {
        CHECK(r.isRunning()); r.stop(); CHECK(!r.isRunning());
        RTC_DateTime a = r.getDateTime(); bus.ms(3000); CHECK(unix_of(r.getDateTime()) == unix_of(a)); r.start(); bus.ms(2100); SAME(unix_of(r.getDateTime()), unix_of(a) + 2);
    }
}

static void light() {
    oracle::begin("ltr553");
    Chip *c = bus.add(0x23, "ltr553");
    SensorLTR553 l;
    if (!CHECK(l.begin(sl_i2c, 0x23))) return;
    l.setLightSensorGain(SensorLTR553::ALS_GAIN_1X); l.setLightSensorRate(SensorLTR553::ALS_INTEGRATION_TIME_100MS, SensorLTR553::ALS_MEASUREMENT_TIME_200MS);
    l.enableLightSensor(); l.setProximityRate(SensorLTR553::PS_MEAS_RATE_50MS); l.enableProximity();
    chip_set(c, "lux", 400); chip_set(c, "infrared", 0.2); chip_set(c, "proximity", 0); bus.ms(1000);
    // the datasheet's lux formula, gain 1, 100 ms
    double ch0 = l.getLightSensor(0), ch1 = l.getLightSensor(1), ratio = ch1 / (ch0 + ch1);
    double lux = ratio < 0.45 ? 1.7743 * ch0 + 1.1059 * ch1 : ratio < 0.64 ? 4.2785 * ch0 - 1.9548 * ch1 : 0.5926 * ch0 + 0.1185 * ch1;
    NEAR(lux, 400, 12);
    double far = l.getProximity(); chip_set(c, "proximity", 0.8); bus.ms(200); CHECK(l.getProximity() > far + 500);
    l.setLightSensorGain(SensorLTR553::ALS_GAIN_8X); bus.ms(1000); NEAR(l.getLightSensor(0), ch0 * 8, 20);
}

template <class E> static void expander(E &x, Chip *c, int pins) {
    for (int p = 0; p < pins; p++) {
        std::string out = "out" + std::to_string(p), in = "in" + std::to_string(p);
        x.pinMode(p, OUTPUT);
        x.digitalWrite(p, 1); SAME_AT(out, chip_get(c, out.c_str()), 1);
        x.digitalWrite(p, 0); SAME_AT(out, chip_get(c, out.c_str()), 0);
        x.pinMode(p, INPUT); SAME_AT(out + " input", chip_get(c, out.c_str()), -1);
        chip_set(c, in.c_str(), 1); CHECK(x.digitalRead(p)); chip_set(c, in.c_str(), 0); CHECK(!x.digitalRead(p));
    }
}

static void gauge() {
    oracle::begin("bq27220");
    Chip *c = bus.add(0x55, "bq27220");
    GaugeBQ27220 g;
    if (!CHECK(g.begin(sl_i2c, sl_hal))) return;
    chip_set(c, "level", 0.5); chip_set(c, "usb", 0); chip_set(c, "load_ma", 200); chip_set(c, "temperature", 33); bus.ms(3000);
    CHECK(g.refresh());
    SAME(g.getStateOfCharge(), 50); NEAR(g.getVoltage(), chip_get(c, "battery_mv"), 2); NEAR(g.getCurrent(), -200, 2); NEAR(g.getTemperature(), 33, 0.2);
    CHECK(g.isDischarging()); NEAR(g.getRemainingCapacity(), g.getFullChargeCapacity() * 0.5, 3); NEAR(g.getTimeToEmpty(), g.getRemainingCapacity() * 60.0 / 200, 3);
    CHECK(g.getBatteryStatus().isBatteryPresent()); CHECK(g.getBatteryStatus().isInDischargeMode()); CHECK(!g.getBatteryStatus().isFullChargeDetected());
    chip_set(c, "usb", 1); bus.ms(3000); CHECK(g.refresh()); CHECK(g.isCharging()); CHECK(g.getTimeToFull() < 65535);
    CHECK(g.setNewCapacity(1300, 1300)); bus.ms(3000); CHECK(g.refresh()); SAME(g.getDesignCapacity(), 1300); SAME(g.getFullChargeCapacity(), 1300);
    SAME(g.getChipID(), 0x0220);
}

int main() {
    qmi8658();
    oracle::begin("pcf85063a");
    { Chip *c = bus.add(0x51, "pcf85063a"); SensorPCF85063 r; if (CHECK(r.begin(sl_i2c))) rtc(r, c, true); }
    oracle::begin("bm8563 (SensorLib)");
    { Chip *c = bus.add(0x51, "bm8563"); SensorPCF8563 r; if (CHECK(r.begin(sl_i2c))) rtc(r, c, false); }
    light();
    oracle::begin("xl9555");
    { Chip *c = bus.add(0x20, "xl9555"); IoExpanderXL9555 x; if (CHECK(x.begin(sl_i2c, 0x20))) expander(x, c, 16); }
    oracle::begin("aw9523b");
    { Chip *c = bus.add(0x58, "aw9523b"); IoExpanderAW9523 x; if (CHECK(x.begin(sl_i2c, 0x58))) { x.setPort0PushPull(true); expander(x, c, 16); } }
    gauge();
    return oracle::finish("sensorlib");
}
