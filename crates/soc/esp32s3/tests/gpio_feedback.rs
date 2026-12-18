const GPIO: u32 = 0x6000_4000;
const CPU_HZ: u64 = 240000000;
macro_rules! machine {
    () => {
        esp32s3::machine_at_240([0; 6])
    };
}
macro_rules! irq_noticed {
    ($b:expr) => {
        $b.irq_dirty
    };
}
include!("../../tests/gpio_feedback.rs");
