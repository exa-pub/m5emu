// include: XPowersLib/src
// sources: XPowersLib/src/XPowersLibInterface.cpp
// flags: -DESP_IDF_VERSION_VAL(a,b,c)=1
// XPowersLib (AXP2101, AXP192, SY6970) against the models: every rail set and read in the
// library's millivolts, the supply around the chip as its status and ADC calls report it, the
// key and the plug as its interrupts.
#include "oracle.hpp"
#include <cstdint>
#include "XPowersAXP2101.hpp"
#include "XPowersAXP192.hpp"
#include "PowersSY6970.hpp"
using oracle::bus;

static int rd(uint8_t a, uint8_t r, uint8_t *d, uint8_t n) { return bus.read_reg(a, r, d, n) ? 0 : -1; }
static int wr(uint8_t a, uint8_t r, uint8_t *d, uint8_t n) { return bus.write_reg(a, r, d, n) ? 0 : -1; }

#define RAIL(pm, chip, NAME, rail, from, to, step)                                              \
    for (int mv = from; mv <= to; mv += step) {                                                 \
        std::string at = std::string(rail) + " " + std::to_string(mv);                          \
        pm.enable##NAME();                                                                      \
        if (!pm.set##NAME##Voltage(mv)) { SAME_AT(at, 0, mv); continue; }                       \
        SAME_AT(at, pm.get##NAME##Voltage(), mv);                                               \
        SAME_AT(at, chip_get(chip, rail), mv);                                                  \
        if (mv == from) { CHECK(pm.isEnable##NAME()); pm.disable##NAME(); CHECK(!pm.isEnable##NAME()); SAME_AT(at + " off", chip_get(chip, rail), 0); pm.enable##NAME(); } \
    }

static void axp2101() {
    oracle::begin("axp2101");
    Chip *c = bus.add(0x34, "axp2101");
    XPowersAXP2101 pm(0x34, rd, wr);
    CHECK(pm.init());
    SAME(pm.getChipID(), 0x4a);
    // the ESP32's own rail (DCDC1) last: 1.5..3.4 V in 100 mV
    RAIL(pm, c, DC1, "dcdc1", 1500, 3400, 100)
    RAIL(pm, c, DC2, "dcdc2", 500, 1200, 10)
    RAIL(pm, c, DC2, "dcdc2", 1220, 1540, 20)
    RAIL(pm, c, DC3, "dcdc3", 500, 1200, 10)
    RAIL(pm, c, DC3, "dcdc3", 1220, 1540, 20)
    RAIL(pm, c, DC3, "dcdc3", 1600, 3400, 100)
    RAIL(pm, c, DC4, "dcdc4", 500, 1200, 10)
    RAIL(pm, c, DC4, "dcdc4", 1220, 1840, 20)
    RAIL(pm, c, DC5, "dcdc5", 1400, 3700, 100)
    RAIL(pm, c, ALDO1, "aldo1", 500, 3500, 100)
    RAIL(pm, c, ALDO2, "aldo2", 500, 3500, 100)
    RAIL(pm, c, ALDO3, "aldo3", 500, 3500, 100)
    RAIL(pm, c, ALDO4, "aldo4", 500, 3500, 100)
    RAIL(pm, c, BLDO1, "bldo1", 500, 3500, 100)
    RAIL(pm, c, BLDO2, "bldo2", 500, 3500, 100)
    RAIL(pm, c, CPUSLDO, "cpusldo", 500, 1400, 50)
    RAIL(pm, c, DLDO1, "dldo1", 500, 3400, 100)
    RAIL(pm, c, DLDO2, "dldo2", 500, 1400, 100)   // the datasheet says 50 mV steps, the library 100

    // the supply: plugged in and charging, then on the cell
    pm.enableBattDetection(); pm.enableVbusVoltageMeasure(); pm.enableBattVoltageMeasure(); pm.enableSystemVoltageMeasure(); pm.enableTemperatureMeasure();
    chip_set(c, "level", 0.5); chip_set(c, "usb", 1); chip_set(c, "temperature", 41);
    pm.enableCellbatteryCharge();
    CHECK(pm.isBatteryConnect()); CHECK(pm.isVbusIn()); CHECK(pm.isVbusGood()); CHECK(pm.isCharging()); CHECK(!pm.isDischarge());
    SAME(pm.getChargerStatus(), XPOWERS_AXP2101_CHG_CC_STATE);
    SAME(pm.getBatteryPercent(), 50);
    NEAR(pm.getBattVoltage(), chip_get(c, "battery_mv"), 1);
    NEAR(pm.getVbusVoltage(), 5000, 250);
    NEAR(pm.getTemperature(), 41, 0.2);
    CHECK(pm.getSystemVoltage() > 4500);
    pm.disableCellbatteryCharge();
    bus.ms(10);
    CHECK(!pm.isCharging());
    pm.enableCellbatteryCharge();
    struct { uint8_t code; double ma; } cc[] = {{XPOWERS_AXP2101_CHG_CUR_100MA, 100}, {XPOWERS_AXP2101_CHG_CUR_175MA, 175}, {XPOWERS_AXP2101_CHG_CUR_200MA, 200}, {XPOWERS_AXP2101_CHG_CUR_300MA, 300}, {XPOWERS_AXP2101_CHG_CUR_1000MA, 1000}};
    for (auto &x : cc) { CHECK(pm.setChargerConstantCurr(x.code)); SAME(pm.getChargerConstantCurr(), x.code); SAME(chip_get(c, "charge_ma"), x.ma); }
    chip_set(c, "level", 1.0);
    bus.ms(10);
    SAME(pm.getChargerStatus(), XPOWERS_AXP2101_CHG_DONE_STATE);
    CHECK(!pm.isCharging());

    // the key, the plug and the charger as interrupts
    chip_set(c, "level", 0.5);
    pm.disableIRQ(XPOWERS_AXP2101_ALL_IRQ); pm.clearIrqStatus();
    pm.enableIRQ(XPOWERS_AXP2101_VBUS_INSERT_IRQ | XPOWERS_AXP2101_VBUS_REMOVE_IRQ | XPOWERS_AXP2101_PKEY_SHORT_IRQ | XPOWERS_AXP2101_PKEY_LONG_IRQ |
                 XPOWERS_AXP2101_PKEY_NEGATIVE_IRQ | XPOWERS_AXP2101_PKEY_POSITIVE_IRQ | XPOWERS_AXP2101_BAT_CHG_START_IRQ | XPOWERS_AXP2101_BAT_CHG_DONE_IRQ);
    SAME(chip_get(c, "irq"), -1);   // released
    chip_set(c, "usb", 0); bus.ms(10);
    pm.getIrqStatus();
    CHECK(pm.isVbusRemoveIrq()); CHECK(!pm.isVbusInsertIrq()); CHECK(pm.isDischarge()); CHECK(!pm.isVbusIn());
    SAME(chip_get(c, "irq"), 0);
    pm.clearIrqStatus(); pm.getIrqStatus();
    CHECK(!pm.isVbusRemoveIrq());
    SAME(chip_get(c, "irq"), -1);
    chip_set(c, "usb", 1); bus.ms(10);
    pm.getIrqStatus();
    CHECK(pm.isVbusInsertIrq()); CHECK(pm.isBatChargeStartIrq());
    pm.clearIrqStatus();
    chip_set(c, "key", 1); bus.ms(100);
    pm.getIrqStatus();
    CHECK(pm.isPekeyNegativeIrq()); CHECK(!pm.isPekeyPositiveIrq()); CHECK(!pm.isPekeyShortPressIrq());
    chip_set(c, "key", 0); bus.ms(10);
    pm.getIrqStatus();
    CHECK(pm.isPekeyPositiveIrq()); CHECK(pm.isPekeyShortPressIrq()); CHECK(!pm.isPekeyLongPressIrq());
    pm.clearIrqStatus();
    chip_set(c, "key", 1); bus.ms(3000);
    pm.getIrqStatus();
    CHECK(pm.isPekeyLongPressIrq());
    pm.clearIrqStatus();
    // off after the time the library sets, only when the long press may switch off
    pm.setPowerKeyPressOffTime(XPOWERS_POWEROFF_4S);
    pm.enablePwronShutPMIC(); pm.setLongPressPowerOFF();
    chip_set(c, "key", 0); bus.ms(10);
    chip_set(c, "key", 1); bus.ms(3900); SAME(chip_get(c, "powered"), 1);
    bus.ms(200); SAME(chip_get(c, "powered"), 0);
    chip_set(c, "key", 0); chip_set(c, "key", 1); bus.ms(10); SAME(chip_get(c, "powered"), 1); chip_set(c, "key", 0);
    // storage and the thresholds
    uint8_t w[4] = {1, 2, 3, 4}, r[4] = {0};
    pm.writeDataBuffer(w, 4); pm.readDataBuffer(r, 4); CHECK(!memcmp(w, r, 4));
    CHECK(pm.setSysPowerDownVoltage(2900)); SAME(pm.getSysPowerDownVoltage(), 2900);
    pm.setLowBatWarnThreshold(10); SAME(pm.getLowBatWarnThreshold(), 10);
    pm.setLowBatShutdownThreshold(5); SAME(pm.getLowBatShutdownThreshold(), 5);
    chip_set(c, "battery_present", 0); bus.ms(10);
    CHECK(!pm.isBatteryConnect()); SAME(pm.getBattVoltage(), 0); SAME(pm.getBatteryPercent(), -1);
    pm.shutdown(); SAME(chip_get(c, "powered"), 0);
}

static void axp192() {
    oracle::begin("axp192");
    Chip *c = bus.add(0x34, "axp192");
    XPowersAXP192 pm(0x34, rd, wr);
    CHECK(pm.init());
    SAME(pm.getChipID(), 0x03);
    RAIL(pm, c, DC1, "dcdc1", 700, 3500, 25)
    RAIL(pm, c, DC2, "dcdc2", 700, 2275, 25)
    RAIL(pm, c, DC3, "dcdc3", 700, 3500, 25)
    RAIL(pm, c, LDO2, "ldo2", 1800, 3300, 100)
    RAIL(pm, c, LDO3, "ldo3", 1800, 3300, 100)
    // setLDOioVoltage ORs its code into what the register holds: clear it before each voltage
    for (int mv = 1800; mv <= 3300; mv += 100) { bus.set_reg(0x34, 0x91, 0); pm.enableLDOio(); CHECK(pm.setLDOioVoltage(mv)); SAME(pm.getLDOioVoltage(), mv); SAME(chip_get(c, "ldoio0"), mv); }
    pm.disableExternalPin(); SAME(chip_get(c, "exten"), 0); pm.enableExternalPin(); SAME(chip_get(c, "exten"), 1); CHECK(pm.isEnableExternalPin());

    // ACIN on the model's `usb`, VBUS on its `bus5v`
    pm.enableBattVoltageMeasure(); pm.enableVbusVoltageMeasure(); pm.enableSystemVoltageMeasure(); pm.enableTemperatureMeasure();
    chip_set(c, "level", 0.5); chip_set(c, "usb", 0); chip_set(c, "bus5v", 1); chip_set(c, "temperature", 41);
    pm.enableCharge();
    CHECK(pm.isBatteryConnect()); CHECK(pm.isVbusIn()); CHECK(!pm.isAcinIn()); CHECK(pm.isCharging()); CHECK(!pm.isDischarge());
    NEAR(pm.getBattVoltage(), chip_get(c, "battery_mv"), 2);
    NEAR(pm.getVbusVoltage(), 5000, 250);
    NEAR(pm.getTemperature(), 41, 0.2);
    struct { uint8_t code; double ma; } cc[] = {{XPOWERS_AXP192_CHG_CUR_100MA, 100}, {XPOWERS_AXP192_CHG_CUR_190MA, 190}, {XPOWERS_AXP192_CHG_CUR_280MA, 280}, {XPOWERS_AXP192_CHG_CUR_450MA, 450}, {XPOWERS_AXP192_CHG_CUR_780MA, 780}, {XPOWERS_AXP192_CHG_CUR_1320MA, 1320}};
    for (auto &x : cc) { CHECK(pm.setChargerConstantCurr(x.code)); SAME(chip_get(c, "charge_ma"), x.ma); NEAR(pm.getBatteryChargeCurrent(), x.ma, 1); }
    pm.setChargerConstantCurr(XPOWERS_AXP192_CHG_CUR_100MA);
    pm.disableIRQ(0xffffffffffull); pm.clearIrqStatus();
    pm.enableIRQ(XPOWERS_AXP192_VBUS_REMOVE_IRQ | XPOWERS_AXP192_VBUS_INSERT_IRQ | XPOWERS_AXP192_ACIN_CONNECT_IRQ | XPOWERS_AXP192_ACIN_REMOVED_IRQ | XPOWERS_AXP192_PKEY_SHORT_IRQ | XPOWERS_AXP192_PKEY_LONG_IRQ | XPOWERS_AXP192_BAT_CHG_START_IRQ | XPOWERS_AXP192_BAT_REMOVE_IRQ);
    SAME(chip_get(c, "irq"), -1);
    chip_set(c, "bus5v", 0); chip_set(c, "load_ma", 150); bus.ms(10);
    pm.getIrqStatus();
    CHECK(pm.isVbusRemoveIrq()); CHECK(!pm.isVbusInsertIrq()); CHECK(pm.isDischarge()); CHECK(!pm.isCharging());
    SAME(chip_get(c, "irq"), 0);
    NEAR(pm.getBattDischargeCurrent(), 150, 1);
    pm.clearIrqStatus(); SAME(chip_get(c, "irq"), -1);
    chip_set(c, "usb", 1); bus.ms(10);
    pm.getIrqStatus();
    CHECK(pm.isAcinInserIrq()); CHECK(pm.isBatChargeStartIrq()); CHECK(pm.isAcinIn());
    pm.clearIrqStatus();
    chip_set(c, "key", 1); bus.ms(100); chip_set(c, "key", 0); bus.ms(10);
    pm.getIrqStatus(); CHECK(pm.isPekeyShortPressIrq()); CHECK(!pm.isPekeyLongPressIrq()); pm.clearIrqStatus();
    chip_set(c, "key", 1); bus.ms(3000);
    pm.getIrqStatus(); CHECK(pm.isPekeyLongPressIrq()); pm.clearIrqStatus();
    chip_set(c, "key", 0);
    // the coulomb counter: an hour at 150 mA out of the cell
    chip_set(c, "usb", 0); chip_set(c, "level", 1.0); bus.ms(1);
    pm.clearCoulomb(); pm.enableCoulomb();
    for (int i = 0; i < 3600; i++) bus.pass(1000000000ull);
    NEAR(pm.getCoulombData(), -150, 1);
    // the GPIOs
    bus.set_reg(0x34, 0x92, 0);   // the library's pinMode(OUTPUT) writes nothing
    pm.digitalWrite(1, 0); SAME(chip_get(c, "gpio1"), 0);
    pm.digitalWrite(1, 1); CHECK(chip_get(c, "gpio1") != 0);
    CHECK(pm.setSysPowerDownVoltage(2900)); SAME(pm.getSysPowerDownVoltage(), 2900);
    chip_set(c, "battery_present", 0); bus.ms(1);
    CHECK(!pm.isBatteryConnect());
    chip_set(c, "usb", 1); chip_set(c, "battery_present", 1);
    pm.shutdown(); SAME(chip_get(c, "powered"), 0);
}

static void sy6970() {
    oracle::begin("sy6970");
    Chip *c = bus.add(0x6a, "sy6970");
    PowersSY6970 pm(0x6a, rd, wr);
    CHECK(pm.init());
    chip_set(c, "usb", 1); chip_set(c, "level", 0.5);
    pm.enableMeasure(PowersSY6970::CONTINUOUS);
    bus.ms(1100);
    CHECK(pm.isVbusIn()); CHECK(pm.isPowerGood()); CHECK(pm.isCharging()); CHECK(!pm.isChargeDone());
    NEAR(pm.getBattVoltage(), chip_get(c, "battery_mv"), 20);
    NEAR(pm.getVbusVoltage(), 5000, 250);
    for (int ma : {64, 512, 1024, 2048}) {
        CHECK(pm.setChargerConstantCurr(ma)); SAME(pm.getChargerConstantCurr(), ma);
    }
    pm.setChargerConstantCurr(512); bus.ms(1100);
    NEAR(pm.getChargeCurrent(), chip_get(c, "charge_ma"), 50);
    NEAR(pm.getSystemVoltage(), chip_get(c, "battery_mv") + 100, 700);
    for (int mv : {3856, 4208, 4352, 4608}) { CHECK(pm.setChargeTargetVoltage(mv)); SAME(pm.getChargeTargetVoltage(), mv); }
    for (int ma : {100, 500, 1500, 3250}) { CHECK(pm.setInputCurrentLimit(ma)); SAME(pm.getInputCurrentLimit(), ma); }
    pm.disableCharge(); bus.ms(1); CHECK(!pm.isCharging()); CHECK(!pm.isEnableCharge()); pm.enableCharge(); CHECK(pm.isEnableCharge());
    chip_set(c, "level", 1.0); bus.ms(1); CHECK(pm.isChargeDone());
    chip_set(c, "usb", 0); bus.ms(1100);
    CHECK(!pm.isVbusIn()); CHECK(!pm.isCharging()); SAME(pm.getVbusVoltage(), 0);
    pm.getFaultStatus(); CHECK(!pm.isWatchdogFault()); CHECK(!pm.isBatteryFault()); CHECK(!pm.isChargeFault());
    pm.shutdown(); bus.ms(20000); SAME(chip_get(c, "powered"), 0);
}

int main() {
    axp2101();
    axp192();
    sy6970();
    return oracle::finish("power_xpowers");
}
