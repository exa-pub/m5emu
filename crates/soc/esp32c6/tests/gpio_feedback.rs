const GPIO: u32 = 0x6009_1000;
const CPU_HZ: u64 = 160000000;
macro_rules! machine {
    () => {
        esp32c6::machine([0; 6], 4 << 20)
    };
}
/// The lines are marked for the machine, or (a write that changes no offered interrupt) derived
/// already by the bus.
macro_rules! irq_noticed {
    ($b:expr) => {
        $b.irq_dirty || !$b.lines_stale
    };
}
include!("../../tests/gpio_feedback.rs");
