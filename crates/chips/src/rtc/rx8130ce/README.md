# RX8130CE

Epson RTC, I2C, I2C address 0x32.

## For the model

- Epson RTC with backup-battery switch.
- m5emu: not modelled.

## Datasheets

- [Product page (Epson)](https://www5.epsondevice.com/en/products/rtc/rx8130ce.html)
- [RX8130CE_cn.pdf](https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1132/RX8130CE_cn.pdf) (m5stack-doc.oss-cn-shenzhen.aliyuncs.com copy, from the research)

## Reference drivers

- [M5Unified: rtc/RX8130_Class.inl](https://github.com/m5stack/M5Unified/blob/master/src/utility/rtc/RX8130_Class.inl)
- [linux: rtc/rtc-ds1307.c](https://github.com/torvalds/linux/blob/master/drivers/rtc/rtc-ds1307.c)

## Devices using it (4 families, 4 variants)

[m5stack/chain_captain](../../../../../devices/m5stack/src/chain_captain), [m5stack/corep4x](../../../../../devices/m5stack/src/corep4x), [m5stack/stopwatch](../../../../../devices/m5stack/src/stopwatch), [m5stack/tab5](../../../../../devices/m5stack/src/tab5)
