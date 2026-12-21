// Bosch's SensorAPI drivers (BMI270, BMM150) against the models.
// include: BMI270_SensorAPI BMM150_SensorAPI
// sources: BMI270_SensorAPI/bmi2.c BMI270_SensorAPI/bmi270.c BMM150_SensorAPI/bmm150.c
#include "oracle.hpp"
extern "C" {
#include "bmi270.h"
#include "bmm150.h"
}
using oracle::bus;

static uint8_t bmi = 0x68, bmm = 0x10;
static int8_t rd(uint8_t r, uint8_t *d, uint32_t n, void *a) { return bus.read_reg(*(uint8_t *)a, r, d, n) ? 0 : -1; }
static int8_t wr(uint8_t r, const uint8_t *d, uint32_t n, void *a) { return bus.write_reg(*(uint8_t *)a, r, d, n) ? 0 : -1; }
static void us(uint32_t t, void *) { oracle_delay_us(t); }
#define OK(call) SAME(call, 0)

static void set3(Chip *c, char kind, float x, float y, float z) { char k[3] = {kind, 'x', 0}; chip_set(c, k, x); k[1] = 'y'; chip_set(c, k, y); k[1] = 'z'; chip_set(c, k, z); }

static void bmi270() {
    oracle::begin("bmi270 (SensorAPI)");
    Chip *c = bus.add(0x68, "bmi270+bmm150");
    bmi2_dev d = {};
    d.intf = BMI2_I2C_INTF; d.read = rd; d.write = wr; d.delay_us = us; d.intf_ptr = &bmi; d.read_write_len = 32; d.config_file_ptr = nullptr;
    OK(bmi270_init(&d));
    SAME(d.chip_id, BMI270_CHIP_ID);
    uint8_t sens[] = {BMI2_ACCEL, BMI2_GYRO};
    bmi2_sens_config cfg[2] = {}; cfg[0].type = BMI2_ACCEL; cfg[1].type = BMI2_GYRO;
    OK(bmi2_get_sensor_config(cfg, 2, &d));
    SAME(cfg[0].cfg.acc.odr, BMI2_ACC_ODR_100HZ); SAME(cfg[0].cfg.acc.range, BMI2_ACC_RANGE_8G);
    SAME(cfg[1].cfg.gyr.odr, BMI2_GYR_ODR_200HZ); SAME(cfg[1].cfg.gyr.range, BMI2_GYR_RANGE_2000);
    OK(bmi2_sensor_enable(sens, 2, &d));
    for (int range = 0; range < 4; range++) {
        cfg[0].cfg.acc.range = range; cfg[0].cfg.acc.odr = BMI2_ACC_ODR_100HZ; cfg[0].cfg.acc.bwp = BMI2_ACC_NORMAL_AVG4; cfg[0].cfg.acc.filter_perf = BMI2_PERF_OPT_MODE;
        cfg[1].cfg.gyr.range = range; cfg[1].cfg.gyr.odr = BMI2_GYR_ODR_100HZ; cfg[1].cfg.gyr.bwp = BMI2_GYR_NORMAL_MODE; cfg[1].cfg.gyr.noise_perf = BMI2_PERF_OPT_MODE; cfg[1].cfg.gyr.filter_perf = BMI2_PERF_OPT_MODE;
        OK(bmi2_set_sensor_config(cfg, 2, &d));
        set3(c, 'a', 1, -0.5f, 0.25f); set3(c, 'g', 100, -200, 50); bus.ms(30);
        bmi2_sens_data s = {};
        OK(bmi2_get_sensor_data(&s, &d));
        CHECK(s.status & BMI2_DRDY_ACC); CHECK(s.status & BMI2_DRDY_GYR);
        double g = (2 << range) / 32768.0, dps = (2000 >> range) / 32768.0;
        NEAR(s.acc.x * g, 1, 0.001); NEAR(s.acc.y * g, -0.5, 0.001); NEAR(s.acc.z * g, 0.25, 0.001);
        NEAR(s.gyr.x * dps, 100, 0.1); NEAR(s.gyr.y * dps, -200, 0.1); NEAR(s.gyr.z * dps, 50, 0.1);
    }
    // data ready at 100 Hz, both ways of asking
    int n = 0, m = 0; uint16_t st; uint8_t status; bmi2_sens_data s = {};
    bmi2_get_int_status(&st, &d); bmi2_get_sensor_data(&s, &d);
    uint64_t t0 = bus.now;
    while (bus.now < t0 + 1000000000ull) {
        bmi2_get_int_status(&st, &d); if (st & BMI2_ACC_DRDY_INT_MASK) n++;
        bmi2_get_status(&status, &d); if (status & BMI2_DRDY_ACC) { m++; bmi2_get_sensor_data(&s, &d); }
        bus.pass(300000);
    }
    NEAR(n, 100, 2); NEAR(m, 100, 2);
    int16_t t; chip_set(c, "temperature", 41); OK(bmi2_get_temperature_data(&t, &d)); NEAR(23 + t / 512.0, 41, 0.1);
    // sensor time: 39.0625 us a tick
    bmi2_get_sensor_data(&s, &d); uint32_t st0 = s.sens_time; bus.pass(1000000000ull); bmi2_get_sensor_data(&s, &d); NEAR(s.sens_time - st0, 25600, 50);

    // the FIFO, with and without headers, through the library's parser
    static uint8_t buf[2100]; bmi2_sens_axes_data fa[200], fg[200];
    set3(c, 'a', 0, 0, 1); set3(c, 'g', 10, 20, 30);
    cfg[0].cfg.acc.range = BMI2_ACC_RANGE_4G; cfg[1].cfg.gyr.range = BMI2_GYR_RANGE_500; OK(bmi2_set_sensor_config(cfg, 2, &d));
    OK(bmi2_set_adv_power_save(BMI2_DISABLE, &d));
    for (int header = 0; header < 2; header++) {
        OK(bmi2_set_fifo_config(BMI2_FIFO_ALL_EN | BMI2_FIFO_HEADER_EN, BMI2_DISABLE, &d));
        OK(bmi2_set_fifo_config(BMI2_FIFO_ACC_EN | BMI2_FIFO_GYR_EN | (header ? BMI2_FIFO_HEADER_EN | BMI2_FIFO_TIME_EN : 0), BMI2_ENABLE, &d));
        OK(bmi2_set_fifo_wm(60, &d));
        while (bus.now % 10000000 > 500000) bus.pass(100000);   // just after a sample
        OK(bmi2_set_command_register(BMI2_FIFO_FLUSH_CMD, &d));
        uint16_t len = 1; OK(bmi2_get_fifo_length(&len, &d)); SAME(len, 0);
        bmi2_get_int_status(&st, &d); CHECK(!(st & BMI2_FWM_INT_STATUS_MASK));
        bus.ms(200);
        OK(bmi2_get_fifo_length(&len, &d)); SAME(len, 20 * (header ? 13 : 12));
        bmi2_get_int_status(&st, &d); CHECK(st & BMI2_FWM_INT_STATUS_MASK); CHECK(!(st & BMI2_FFULL_INT_STATUS_MASK));
        bmi2_fifo_frame f = {}; f.data = buf; f.length = len + (header ? 4 : 0);
        OK(bmi2_read_fifo_data(&f, &d));
        uint16_t na = 200, ng = 200;
        bmi2_extract_accel(fa, &na, &f, &d); bmi2_extract_gyro(fg, &ng, &f, &d);
        SAME(na, 20); SAME(ng, 20);
        for (int i = 0; i < na && i < 20; i++) { NEAR(fa[i].z * 4 / 32768.0, 1, 0.001); SAME(fa[i].x, 0); NEAR(fg[i].x * 500 / 32768.0, 10, 0.02); NEAR(fg[i].z * 500 / 32768.0, 30, 0.02); }
        OK(bmi2_get_fifo_length(&len, &d)); SAME(len, 0);
        if (header) NEAR(f.sensor_time & 0xffffff, (bus.now * 256 / 10000000) & 0xffffff, 200);
        bus.ms(3000);
        bmi2_get_int_status(&st, &d); CHECK(st & BMI2_FFULL_INT_STATUS_MASK);
        OK(bmi2_get_fifo_length(&len, &d)); CHECK(len <= 2048 && len > 2048 - 26);
    }
    OK(bmi2_set_fifo_config(BMI2_FIFO_ALL_EN | BMI2_FIFO_HEADER_EN, BMI2_DISABLE, &d));

    // the magnetometer behind the auxiliary interface, through the BMM150's own driver
    set3(c, 'm', 20, -30, 45);
    OK(bmi2_perform_accel_self_test(&d));
    OK(bmi270_init(&d)); OK(bmi2_do_gyro_st(&d));
    OK(bmi2_soft_reset(&d));
}

static bmi2_dev *aux_host;
static int8_t aux_rd(uint8_t r, uint8_t *b, uint32_t n, void *) { return bmi2_read_aux_man_mode(r, b, n, aux_host); }
static int8_t aux_wr(uint8_t r, const uint8_t *b, uint32_t n, void *) { return bmi2_write_aux_man_mode(r, b, n, aux_host); }

static void field(bmm150_dev &d, Chip *c, double tol) {
    OK(bmm150_init(&d)); SAME(d.chip_id, BMM150_CHIP_ID);
    bmm150_settings s = {};
    s.pwr_mode = BMM150_POWERMODE_NORMAL; OK(bmm150_set_op_mode(&s, &d));
    for (int preset : {BMM150_PRESETMODE_LOWPOWER, BMM150_PRESETMODE_REGULAR, BMM150_PRESETMODE_HIGHACCURACY, BMM150_PRESETMODE_ENHANCED}) { s.preset_mode = preset; OK(bmm150_set_presetmode(&s, &d)); }
    float f[][3] = {{20, -30, 45}, {-48, 5, -40}, {900, -900, 1500}, {0, 0, 0}};
    for (auto &x : f) {
        set3(c, 'm', x[0], x[1], x[2]); bus.ms(250);
        bmm150_mag_data m; bmm150_read_mag_data(&m, &d); bus.ms(250); OK(bmm150_read_mag_data(&m, &d));
        NEAR(m.x, x[0], tol + std::fabs(x[0]) * 0.01); NEAR(m.y, x[1], tol + std::fabs(x[1]) * 0.01); NEAR(m.z, x[2], tol + std::fabs(x[2]) * 0.01);
    }
}
static void bmm150() {
    oracle::begin("bmm150 (SensorAPI)");
    Chip *c = bus.add(0x10, "bmm150");
    bmm150_dev d = {}; d.intf = BMM150_I2C_INTF; d.read = rd; d.write = wr; d.delay_us = us; d.intf_ptr = &bmm;
    field(d, c, 1);
    // data ready at the output data rate
    bmm150_settings s = {}; s.data_rate = BMM150_DATA_RATE_20HZ; s.pwr_mode = BMM150_POWERMODE_NORMAL;
    OK(bmm150_set_sensor_settings(BMM150_SEL_DATA_RATE, &s, &d)); OK(bmm150_set_op_mode(&s, &d));
    s.int_settings.drdy_pin_en = 1; OK(bmm150_set_sensor_settings(BMM150_SEL_DRDY_PIN_EN, &s, &d));
    int n = 0; uint64_t t0 = bus.now; bmm150_mag_data m;
    while (bus.now < t0 + 2000000000ull) { bmm150_get_interrupt_status(&d); if (d.int_status & BMM150_INT_ASSERTED_DRDY) { n++; bmm150_read_mag_data(&m, &d); } bus.pass(1000000); }
    NEAR(n, 40, 2);
    OK(bmm150_perform_self_test(BMM150_SELF_TEST_NORMAL, &d));
    OK(bmm150_perform_self_test(BMM150_SELF_TEST_ADVANCED, &d));
    OK(bmm150_soft_reset(&d));

    oracle::begin("bmm150 behind the bmi270");
    c = bus.add(0x68, "bmi270+bmm150");
    bmi2_dev h = {}; h.intf = BMI2_I2C_INTF; h.read = rd; h.write = wr; h.delay_us = us; h.intf_ptr = &bmi; h.read_write_len = 32;
    OK(bmi270_init(&h)); aux_host = &h;
    bmi2_sens_config cfg = {}; cfg.type = BMI2_AUX; OK(bmi2_get_sensor_config(&cfg, 1, &h));
    cfg.cfg.aux.odr = BMI2_AUX_ODR_100HZ; cfg.cfg.aux.aux_en = BMI2_ENABLE; cfg.cfg.aux.i2c_device_addr = 0x10; cfg.cfg.aux.manual_en = BMI2_ENABLE; cfg.cfg.aux.fcu_write_en = BMI2_ENABLE; cfg.cfg.aux.man_rd_burst = BMI2_AUX_READ_LEN_3; cfg.cfg.aux.aux_rd_burst = BMI2_AUX_READ_LEN_3; cfg.cfg.aux.read_addr = BMM150_REG_DATA_X_LSB;
    uint8_t all[] = {BMI2_ACCEL, BMI2_GYRO, BMI2_AUX};
    OK(bmi2_sensor_enable(all, 3, &h)); OK(bmi2_set_sensor_config(&cfg, 1, &h));
    bmm150_dev a = {}; a.intf = BMM150_I2C_INTF; a.read = aux_rd; a.write = aux_wr; a.delay_us = us; a.intf_ptr = &bmm;
    field(a, c, 1);
    // data mode: the sample arrives by itself
    cfg.cfg.aux.manual_en = BMI2_DISABLE; OK(bmi2_set_sensor_config(&cfg, 1, &h));
    set3(c, 'm', 20, -30, 45); bus.ms(500);
    bmi2_sens_data sd = {}; OK(bmi2_get_sensor_data(&sd, &h)); CHECK(sd.status & BMI2_DRDY_AUX);
    OK(bmm150_aux_mag_data(sd.aux_data, &m, &a)); NEAR(m.x, 20, 1); NEAR(m.y, -30, 1); NEAR(m.z, 45, 1);
}

int main() {
    bmi270();
    bmm150();
    return oracle::finish("bosch");
}
