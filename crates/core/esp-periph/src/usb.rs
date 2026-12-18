//! A USB 2.0 full-speed bus at the level of transactions: what a host issues and what a device
//! controller answers. A device controller model implements `UsbPort`; the host on the other end
//! of the cable (esp-soc's `usb_host`) drives it once per frame. Packets are whole and never
//! corrupted, so there are no CRCs, no data-toggle errors and no retries for bit errors — the
//! handshakes that remain are the ones firmware sees (USB 2.0 §8.4.5, §8.5).

/// The device's answer to a token, as the host sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub enum Handshake {
    Ack,
    /// not ready: the host tries again later
    Nak,
    /// the endpoint is halted or the request is not supported
    Stall,
    /// no answer: nothing at that address, or the device is not attached
    Timeout,
}

/// The device side of the cable.
pub trait UsbPort {
    /// The device's D+ pull-up is on: a full-speed device is attached (USB 2.0 §7.1.7.3).
    fn attached(&self) -> bool;
    /// The host starts driving SE0 for a bus reset.
    fn reset_begin(&mut self);
    /// The reset ends; the bus is idle (J) and the device is in the Default state at address 0.
    fn reset_end(&mut self);
    /// A start-of-frame packet with the 11-bit frame number.
    fn sof(&mut self, frame: u16);
    /// A frame passes with no traffic on the bus at all (no SOF): three in a row suspend the
    /// device (USB 2.0 §7.1.7.6).
    fn idle(&mut self);
    /// A SETUP transaction to endpoint 0 of `addr` with its 8-byte data packet.
    fn setup(&mut self, addr: u8, packet: [u8; 8]) -> Handshake;
    /// An OUT transaction: `data` to endpoint `ep` of `addr`.
    fn out(&mut self, addr: u8, ep: u8, data: &[u8]) -> Handshake;
    /// An IN transaction: the device's data packet from endpoint `ep` of `addr`, or its handshake.
    fn input(&mut self, addr: u8, ep: u8) -> Result<Vec<u8>, Handshake>;
}
