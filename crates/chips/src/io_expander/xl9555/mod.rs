//! XINLUDA XL9555 GPIO expander: a part of the PCA953x family, modelled by `io_expander::tca9554`
//! (`Pca953x` with `Variant::Xl9555`), where its registers, behaviour and the guesses are described.
pub use super::tca9554::{Pca953x, Variant};

pub fn new() -> Pca953x { Pca953x::new(Variant::Xl9555) }
