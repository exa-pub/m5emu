//! A USB 2.0 full-speed bus at the level of transactions: what a host issues and what a device
//! controller answers. A device controller model implements `UsbPort`; the host on the other end
//! of the cable (esp-soc's `usb_host`) drives it once per frame. Packets are whole and never
//! corrupted, so there are no CRCs, no data-toggle errors and no retries for bit errors — the
//! handshakes that remain are the ones firmware sees (USB 2.0 §8.4.5, §8.5). The same trait is
//! the cable the other way round: a device model (`ControlPipe` takes its endpoint 0) that a
//! controller in host mode drives (`dwc2`).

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
    /// The emulated time (µs) as the host starts a frame, for a device that keeps time (a
    /// network behind it).
    fn clock(&mut self, _now_us: u64) {}
}

/// The device side of the default control pipe (USB 2.0 §8.5.3, §9.4), for a model of a USB
/// device: it takes the SETUP, data and status transactions to endpoint 0, keeps the device's
/// address and configuration, answers the standard requests from the device's descriptors and
/// hands every other request to `Requests`. Errors in a request are a STALL of its data or
/// status stage (§8.5.3.4); a new SETUP ends a transfer that was going on.
#[derive(Clone, Debug, Default, emu_snap::Snap)]
pub struct ControlPipe {
    /// the address the device answers to, and one SET_ADDRESS gives it once its status stage
    /// has completed (§9.4.6)
    pub address: u8,
    pending_address: Option<u8>,
    /// bConfigurationValue selected, 0 while unconfigured (§9.4.7)
    pub configuration: u8,
    transfer: Option<ControlTransfer>,
    /// bMaxPacketSize0 of the device
    pub max_packet: usize,
}

#[derive(Clone, Debug, Default, emu_snap::Snap)]
struct ControlTransfer {
    setup: [u8; 8],
    /// the data stage of a device-to-host request, and how much of it has gone out
    data_in: Vec<u8>,
    sent: usize,
    /// the data stage of a host-to-device request as received so far
    data_out: Vec<u8>,
    /// the request failed: its remaining stages STALL
    stalled: bool,
    /// the data stage is over; the next token is the status stage
    data_done: bool,
}

/// A standard or class request as the device sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setup { pub request_type: u8, pub request: u8, pub value: u16, pub index: u16, pub length: u16 }
impl Setup {
    pub fn parse(p: &[u8; 8]) -> Setup {
        Setup { request_type: p[0], request: p[1], value: u16::from_le_bytes([p[2], p[3]]), index: u16::from_le_bytes([p[4], p[5]]), length: u16::from_le_bytes([p[6], p[7]]) }
    }
    pub fn device_to_host(&self) -> bool { self.request_type & 0x80 != 0 }
    /// bmRequestType bits 6..5: 0 standard, 1 class, 2 vendor
    pub fn kind(&self) -> u8 { (self.request_type >> 5) & 3 }
}

/// What a device model adds to the control pipe: its descriptors and its own requests.
pub trait Requests {
    /// A descriptor for GET_DESCRIPTOR (§9.4.3): its type, index and language ID. `None` STALLs.
    fn descriptor(&self, kind: u8, index: u8, lang: u16) -> Option<Vec<u8>>;
    /// SET_CONFIGURATION (§9.4.7) with this value (0: back to the Address state); false STALLs.
    fn set_configuration(&mut self, value: u8) -> bool;
    /// SET_INTERFACE (§9.4.10); false STALLs.
    fn set_interface(&mut self, _interface: u16, alternate: u16) -> bool { alternate == 0 }
    /// CLEAR_FEATURE(ENDPOINT_HALT) on an endpoint (§9.4.1): its data toggle and halt are reset.
    fn clear_halt(&mut self, _endpoint: u8) {}
    /// A device-to-host class or vendor request: the data stage, or `None` to STALL.
    fn request_in(&mut self, _setup: &Setup) -> Option<Vec<u8>> { None }
    /// A host-to-device class or vendor request with its data stage: false STALLs.
    fn request_out(&mut self, _setup: &Setup, _data: &[u8]) -> bool { false }
}

impl ControlPipe {
    pub fn new(max_packet: usize) -> Self { ControlPipe { max_packet, ..Default::default() } }
    /// A bus reset: the Default state at address 0, unconfigured (§9.1.1.3).
    pub fn reset(&mut self) { *self = ControlPipe::new(self.max_packet); }
    pub fn addressed(&self, addr: u8) -> bool { self.address == addr }
    pub fn configured(&self) -> bool { self.configuration != 0 }

    /// A SETUP transaction (always acknowledged, §8.5.3): the request's data stage is prepared
    /// now; a host-to-device request runs once its data stage is in.
    pub fn setup(&mut self, packet: [u8; 8], r: &mut dyn Requests) -> Handshake {
        let s = Setup::parse(&packet);
        let mut t = ControlTransfer { setup: packet, ..Default::default() };
        if s.device_to_host() {
            match self.request_in(&s, r) {
                Some(mut d) => { d.truncate(s.length as usize); t.data_in = d; }
                None => t.stalled = true,
            }
            if s.length == 0 { t.data_done = true; }
        } else if s.length == 0 {
            t.data_done = true;
            t.stalled = !self.request_out(&s, &[], r);
        }
        self.transfer = Some(t);
        Handshake::Ack
    }

    fn request_in(&mut self, s: &Setup, r: &mut dyn Requests) -> Option<Vec<u8>> {
        if s.kind() != 0 { return r.request_in(s); }
        match s.request {
            0 => Some(vec![0, 0]),                                               // GET_STATUS
            6 => r.descriptor((s.value >> 8) as u8, s.value as u8, s.index),      // GET_DESCRIPTOR
            8 => Some(vec![self.configuration]),                                 // GET_CONFIGURATION
            10 => Some(vec![0]),                                                 // GET_INTERFACE
            _ => None,
        }
    }
    fn request_out(&mut self, s: &Setup, data: &[u8], r: &mut dyn Requests) -> bool {
        if s.kind() != 0 { return r.request_out(s, data); }
        match s.request {
            1 => { if s.request_type & 0x1f == 2 && s.value == 0 { r.clear_halt(s.index as u8); } true }   // CLEAR_FEATURE
            3 => true,                                                                                     // SET_FEATURE
            5 => { self.pending_address = Some((s.value & 0x7f) as u8); true }                            // SET_ADDRESS
            9 => { let ok = r.set_configuration(s.value as u8); if ok { self.configuration = s.value as u8; } ok }
            11 => r.set_interface(s.index, s.value),
            _ => false,
        }
    }

    /// An OUT transaction to endpoint 0: a data packet of a host-to-device request, or the
    /// zero-length status stage of a device-to-host one.
    pub fn out(&mut self, data: &[u8], r: &mut dyn Requests) -> Handshake {
        let Some(mut t) = self.transfer.take() else { return Handshake::Stall };
        if t.stalled { self.transfer = Some(t); return Handshake::Stall; }
        let s = Setup::parse(&t.setup);
        if s.device_to_host() {
            // the status stage (§8.5.3): the transfer is over
            return Handshake::Ack;
        }
        if t.data_done { self.transfer = Some(t); return Handshake::Stall; }
        t.data_out.extend_from_slice(data);
        if t.data_out.len() >= s.length as usize || data.len() < self.max_packet {
            t.data_done = true;
            let d = std::mem::take(&mut t.data_out);
            t.stalled = !self.request_out(&s, &d, r);
        }
        self.transfer = Some(t);
        Handshake::Ack
    }

    /// An IN transaction to endpoint 0: the next packet of a device-to-host data stage (a short
    /// or zero-length one ends it, §5.5.3), or the zero-length status stage of a host-to-device
    /// request, after which a SET_ADDRESS takes effect.
    pub fn input(&mut self) -> Result<Vec<u8>, Handshake> {
        let Some(t) = self.transfer.as_mut() else { return Err(Handshake::Stall) };
        if t.stalled { return Err(Handshake::Stall); }
        let s = Setup::parse(&t.setup);
        if s.device_to_host() {
            if t.data_done { return Err(Handshake::Stall); }
            let n = (t.data_in.len() - t.sent).min(self.max_packet);
            let pkt = t.data_in[t.sent..t.sent + n].to_vec();
            t.sent += n;
            // a full packet that reaches wLength, or a short one, ends the data stage
            if n < self.max_packet || t.sent >= s.length as usize { t.data_done = true; }
            return Ok(pkt);
        }
        if !t.data_done { return Err(Handshake::Nak); }
        self.transfer = None;
        if let Some(a) = self.pending_address.take() { self.address = a; }
        Ok(Vec::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Dev { config: u8, last_out: Vec<u8> }
    impl Requests for Dev {
        fn descriptor(&self, kind: u8, _index: u8, _lang: u16) -> Option<Vec<u8>> { (kind == 1).then(|| (0..18).collect()) }
        fn set_configuration(&mut self, value: u8) -> bool { self.config = value; value <= 1 }
        fn request_out(&mut self, _s: &Setup, data: &[u8]) -> bool { self.last_out = data.to_vec(); true }
        fn request_in(&mut self, s: &Setup) -> Option<Vec<u8>> { (s.request == 1).then(|| vec![7; 100]) }
    }

    #[test]
    fn get_descriptor_goes_out_in_packets_and_ends_short() {
        let mut p = ControlPipe::new(8);
        let mut d = Dev { config: 0, last_out: Vec::new() };
        assert_eq!(p.setup([0x80, 6, 0, 1, 0, 0, 64, 0], &mut d), Handshake::Ack);
        assert_eq!(p.input(), Ok((0..8).collect()));
        assert_eq!(p.input(), Ok((8..16).collect()));
        assert_eq!(p.input(), Ok(vec![16, 17]), "a short packet ends the data stage");
        assert_eq!(p.input(), Err(Handshake::Stall), "no more data");
        assert_eq!(p.out(&[], &mut d), Handshake::Ack, "the status stage");
    }

    #[test]
    fn set_address_applies_after_its_status_stage() {
        let mut p = ControlPipe::new(64);
        let mut d = Dev { config: 0, last_out: Vec::new() };
        p.setup([0, 5, 9, 0, 0, 0, 0, 0], &mut d);
        assert!(p.addressed(0));
        assert_eq!(p.input(), Ok(Vec::new()));
        assert!(p.addressed(9));
        p.setup([0, 9, 2, 0, 0, 0, 0, 0], &mut d);
        assert_eq!(p.input(), Err(Handshake::Stall), "configuration 2 does not exist");
        p.setup([0, 9, 1, 0, 0, 0, 0, 0], &mut d);
        assert_eq!(p.input(), Ok(Vec::new()));
        assert!(p.configured());
    }

    #[test]
    fn class_requests_reach_the_device() {
        let mut p = ControlPipe::new(64);
        let mut d = Dev { config: 0, last_out: Vec::new() };
        p.setup([0x21, 0, 0, 0, 0, 0, 70, 0], &mut d);
        assert_eq!(p.out(&[1; 64], &mut d), Handshake::Ack);
        assert_eq!(p.input(), Err(Handshake::Nak), "the data stage is not over");
        assert_eq!(p.out(&[2; 6], &mut d), Handshake::Ack);
        assert_eq!(d.last_out.len(), 70);
        assert_eq!(p.input(), Ok(Vec::new()));
        p.setup([0xa1, 1, 0, 0, 0, 0, 0, 1], &mut d);
        assert_eq!(p.input().unwrap().len(), 64);
        assert_eq!(p.input().unwrap().len(), 36);
        p.setup([0xa1, 2, 0, 0, 0, 0, 0, 1], &mut d);
        assert_eq!(p.input(), Err(Handshake::Stall), "unknown requests STALL");
    }
}
