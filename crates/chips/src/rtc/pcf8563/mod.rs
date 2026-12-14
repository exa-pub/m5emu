//! NXP PCF8563 real-time clock (I2C 0x51). The BM8563 is its register-compatible second
//! source, and one model serves both: control/status 00h-01h, BCD calendar 02h-08h with VL in
//! bit 7 of the seconds, alarm 09h-0Ch, CLKOUT 0Dh, timer control 0Eh, timer 0Fh
//! ([linux rtc-pcf8563.c L24-L60](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/rtc/rtc-pcf8563.c#L24-L60)).
//! See `rtc::bm8563` for what is modelled and what is a guess.
pub use super::bm8563::Bm8563 as Pcf8563;

#[cfg(test)]
mod tests {
    use super::*;
    use esp_periph::i2c::I2cDevice;

    #[test]
    fn linux_probe_reads_the_status_registers() {
        // pcf8563_probe (rtc-pcf8563.c L475-L510): timer source 1/60 Hz set, ST2 = 0; then
        // pcf8563_rtc_read_time (L147-L160) reads 9 bytes from ST1 and checks VL
        let mut c = Pcf8563::at_unix(1_765_000_000);
        c.start(false); c.write(0x0e); let t = { c.start(true); c.read() }; c.start(false); c.write(0x0e); c.write(t | 0x03);
        c.start(false); c.write(0x01); c.write(0x00);
        c.start(false); c.write(0x00); c.start(true);
        let r: Vec<u8> = (0..9).map(|_| c.read()).collect();
        assert_eq!(r[0] & 0x20, 0, "STOP clear: running");
        assert_eq!(r[2] & 0x80, 0, "VL clear: the time is valid");
    }
}
