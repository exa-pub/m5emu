//! Voice and AI co-processors the ESP32 talks to: they run firmware of their own, and are
//! modelled at the interface the ESP32 sees (their control registers and the audio or results
//! they hand over), not as processors.
pub mod hx6538;
pub mod xu316;
pub mod xvf3800;
