//! GT1151: the Goodix model (`touch::gt911`) with `Variant::Gt1151` — product ID "1151" with
//! patch, mask and sensor IDs, a 240-byte configuration at 0x8050 with a 16-bit checksum, up to
//! ten points and a report that ends in a checksum (esp-bsp `esp_lcd_touch_gt1151.c`, linux
//! `goodix.c`). Its default address is 0x14 (esp-bsp `esp_lcd_touch_gt1151.h` L38); like the
//! GT911 it latches 0x5D or 0x14 from INT when reset ends.
pub use super::gt911::{Gt911, Gt911At, Variant, ADDRESS, ADDRESS_BACKUP};

pub fn new(width: u16, height: u16) -> Gt911 { Gt911::new(Variant::Gt1151, width, height) }
