//! A 4G LTE USB dongle in RNDIS mode: what a cellular module (EC800E, ML307R, Air720 and the
//! like, switched to RNDIS by its AT command) shows on its USB port, a USB 2.0 full-speed device
//! with one RNDIS function. The function is the SoC's router to the operator's network: the
//! Ethernet frames it carries go to a `VirtualNet` of its own (DHCP, DNS, the world's endpoints
//! and, when the emulator gives it one, a NAT to the host), as the NT26K's do on its UART.
//!
//! The USB side, as Espressif documents an RNDIS module for its host driver
//! ([usb_rndis.html], "USB Descriptors"): an interface association (class E0h, subclass 01h,
//! protocol 03h: wireless controller, RF, RNDIS) over two interfaces, the communication
//! interface 0 (E0h/01h/03h) with an interrupt IN endpoint 0x85 of 16 bytes polled every 16
//! frames, and the data interface 1 (0Ah) with a bulk IN endpoint 0x87 and a bulk OUT endpoint
//! 0x06 of 64 bytes. The device is composite (class EFh/02h/01h), which iot_usbh_cdc requires of
//! a device whose first interface is not class 02h ([iot_usbh_descriptor.c]
//! `cdc_parse_is_cdc_compliant`). Its VID:PID is the one in the log of Espressif's RNDIS
//! example ([example log]: 2C7C:0903, a Quectel module, the vendor ID Linux names
//! `QUECTEL_VENDOR_ID` in [option.c]).
//!
//! The RNDIS function, as the Linux RNDIS gadget implements the device side of Microsoft's
//! protocol ([rndis.c], [f_rndis.c], constants in [rndis.h]): control messages go to it with
//! SEND_ENCAPSULATED_COMMAND and their completions come back with GET_ENCAPSULATED_RESPONSE,
//! each announced by the RESPONSE_AVAILABLE notification (`01 00 00 00 00 00 00 00`) on the
//! interrupt endpoint; a GET with nothing queued STALLs. INITIALIZE is answered with version
//! 1.0, connectionless, 802.3, one packet per transfer of at most 1580 bytes; QUERY of the OIDs
//! in the gadget's list (the statistics read 0), SET of the packet filter (non-zero starts the
//! data path) and the multicast list, KEEPALIVE, RESET (AddressingReset 1) and HALT. 802.3
//! PERMANENT/CURRENT_ADDRESS is the MAC the host is to use. Data are PACKET_MSGs: a 44-byte
//! header, DataOffset 36, the Ethernet frame right after it; one message per bulk transfer,
//! which ends with a short packet (a zero-length one when the message fills its last packet).
//! The host may put several messages in one OUT transfer: they are taken apart by their
//! MessageLength.
//!
//! The module routes between the RNDIS link and its LTE data connection, whose MTU is smaller
//! than Ethernet's: like a Linux router with `TCPMSS --clamp-mss-to-pmtu` it lowers the MSS
//! option of TCP SYNs passing either way to what fits that MTU.
//!
//! Guesses (in the README): the module is registered and its data call up from power-on, so
//! the medium reads connected at once; the link speed is 10 Mbit/s (LTE Cat.1); the data
//! connection's MTU is 1400 bytes; the MAC, the strings, bcdDevice and the power draw are made
//! up; the network is the world's 10.0.2.x.
//!
//! [usb_rndis.html]: https://docs.espressif.com/projects/esp-iot-solution/en/latest/usb/usb_host/usb_rndis.html
//! [iot_usbh_descriptor.c]: https://components.espressif.com/components/espressif/iot_usbh_cdc/versions/3.1.1
//! [example log]: https://components-file.espressif.com/components/espressif/iot_usbh_rndis/0.3.1/examples/usb_rndis_4g_module/readme.md
//! [option.c]: https://github.com/torvalds/linux/blob/v6.12/drivers/usb/serial/option.c#L251
//! [rndis.c]: https://github.com/torvalds/linux/blob/v6.12/drivers/usb/gadget/function/rndis.c
//! [f_rndis.c]: https://github.com/torvalds/linux/blob/v6.12/drivers/usb/gadget/function/f_rndis.c
//! [rndis.h]: https://github.com/torvalds/linux/blob/v6.12/include/linux/rndis.h
use super::UsbPart;
use esp_periph::usb::{ControlPipe, Handshake, Requests, Setup, UsbPort};
use std::collections::VecDeque;
use world::net::VirtualNet;

pub const VID: u16 = 0x2c7c;
pub const PID: u16 = 0x0903;
/// The MAC the dongle gives the host (802.3 PERMANENT_ADDRESS): made up, locally administered.
pub const HOST_MAC: [u8; 6] = [0x02, 0x2c, 0x7c, 0x09, 0x03, 0x01];
/// OID_GEN_LINK_SPEED in units of 100 bit/s: 10 Mbit/s, LTE Cat.1 (a guess)
const LINK_SPEED: u32 = 100_000;
const MTU: u32 = 1500;
/// The MTU of the LTE data connection (a guess), and the TCP MSS that fits it
const WAN_MTU: u16 = 1400;
const WAN_MSS: u16 = WAN_MTU - 40;
/// rndis.h RNDIS_MAX_TOTAL_SIZE
const MAX_TOTAL_SIZE: u32 = 1558;
const EP0_MPS: usize = 64;
const BULK_MPS: usize = 64;
const EP_NOTIFY: u8 = 5;
const EP_IN: u8 = 7;
const EP_OUT: u8 = 6;
/// Frames are taken from the network at most this often (it is asked at every USB frame).
const POLL_US: u64 = 1_000;
/// What the dongle keeps of frames the host has not fetched yet before it drops more.
const TX_QUEUE: usize = 256;

// RNDIS messages (rndis.h)
const MSG_PACKET: u32 = 0x1;
const MSG_INIT: u32 = 0x2;
const MSG_HALT: u32 = 0x3;
const MSG_QUERY: u32 = 0x4;
const MSG_SET: u32 = 0x5;
const MSG_RESET: u32 = 0x6;
const MSG_KEEPALIVE: u32 = 0x8;
const COMPLETION: u32 = 0x8000_0000;
const STATUS_SUCCESS: u32 = 0;
const STATUS_NOT_SUPPORTED: u32 = 0xc000_00bb;
/// rndis.h RNDIS_DF_CONNECTIONLESS, RNDIS_MEDIUM_802_3, RNDIS_MEDIA_STATE_CONNECTED
const DF_CONNECTIONLESS: u32 = 1;
const MEDIUM_802_3: u32 = 0;
const MEDIA_CONNECTED: u32 = 0;
const PACKET_HEADER: usize = 44;

// OIDs (rndis.h)
const OID_GEN_SUPPORTED_LIST: u32 = 0x0001_0101;
const OID_GEN_HARDWARE_STATUS: u32 = 0x0001_0102;
const OID_GEN_MEDIA_SUPPORTED: u32 = 0x0001_0103;
const OID_GEN_MEDIA_IN_USE: u32 = 0x0001_0104;
const OID_GEN_MAXIMUM_FRAME_SIZE: u32 = 0x0001_0106;
const OID_GEN_LINK_SPEED: u32 = 0x0001_0107;
const OID_GEN_TRANSMIT_BLOCK_SIZE: u32 = 0x0001_010a;
const OID_GEN_RECEIVE_BLOCK_SIZE: u32 = 0x0001_010b;
const OID_GEN_VENDOR_ID: u32 = 0x0001_010c;
const OID_GEN_VENDOR_DESCRIPTION: u32 = 0x0001_010d;
const OID_GEN_CURRENT_PACKET_FILTER: u32 = 0x0001_010e;
const OID_GEN_MAXIMUM_TOTAL_SIZE: u32 = 0x0001_0111;
const OID_GEN_MEDIA_CONNECT_STATUS: u32 = 0x0001_0114;
const OID_GEN_VENDOR_DRIVER_VERSION: u32 = 0x0001_0116;
const OID_GEN_PHYSICAL_MEDIUM: u32 = 0x0001_0202;
const OID_GEN_XMIT_OK: u32 = 0x0002_0101;
const OID_GEN_RCV_OK: u32 = 0x0002_0102;
const OID_GEN_XMIT_ERROR: u32 = 0x0002_0103;
const OID_GEN_RCV_ERROR: u32 = 0x0002_0104;
const OID_GEN_RCV_NO_BUFFER: u32 = 0x0002_0105;
const OID_802_3_PERMANENT_ADDRESS: u32 = 0x0101_0101;
const OID_802_3_CURRENT_ADDRESS: u32 = 0x0101_0102;
const OID_802_3_MULTICAST_LIST: u32 = 0x0101_0103;
const OID_802_3_MAXIMUM_LIST_SIZE: u32 = 0x0101_0104;
const OID_802_3_MAC_OPTIONS: u32 = 0x0101_0105;
const OID_802_3_RCV_ERROR_ALIGNMENT: u32 = 0x0102_0101;
const OID_802_3_XMIT_ONE_COLLISION: u32 = 0x0102_0102;
const OID_802_3_XMIT_MORE_COLLISIONS: u32 = 0x0102_0103;
/// The gadget's `oid_supported_list` without its optional statistics (rndis.c L80-L170).
const SUPPORTED: [u32; 28] = [
    OID_GEN_SUPPORTED_LIST, OID_GEN_HARDWARE_STATUS, OID_GEN_MEDIA_SUPPORTED, OID_GEN_MEDIA_IN_USE,
    OID_GEN_MAXIMUM_FRAME_SIZE, OID_GEN_LINK_SPEED, OID_GEN_TRANSMIT_BLOCK_SIZE, OID_GEN_RECEIVE_BLOCK_SIZE,
    OID_GEN_VENDOR_ID, OID_GEN_VENDOR_DESCRIPTION, OID_GEN_VENDOR_DRIVER_VERSION, OID_GEN_CURRENT_PACKET_FILTER,
    OID_GEN_MAXIMUM_TOTAL_SIZE, OID_GEN_MEDIA_CONNECT_STATUS, OID_GEN_PHYSICAL_MEDIUM,
    OID_GEN_XMIT_OK, OID_GEN_RCV_OK, OID_GEN_XMIT_ERROR, OID_GEN_RCV_ERROR, OID_GEN_RCV_NO_BUFFER,
    OID_802_3_PERMANENT_ADDRESS, OID_802_3_CURRENT_ADDRESS, OID_802_3_MULTICAST_LIST, OID_802_3_MAC_OPTIONS,
    OID_802_3_MAXIMUM_LIST_SIZE, OID_802_3_RCV_ERROR_ALIGNMENT, OID_802_3_XMIT_ONE_COLLISION, OID_802_3_XMIT_MORE_COLLISIONS,
];

const MANUFACTURER: &str = "Quectel";
const PRODUCT: &str = "LTE Module";
const SERIAL: &str = "0123456789ABCDEF";
const FUNCTION: &str = "RNDIS";

fn le(words: &[u32]) -> Vec<u8> { words.iter().flat_map(|w| w.to_le_bytes()).collect() }
fn word(b: &[u8], at: usize) -> u32 { b.get(at..at + 4).map_or(0, |w| u32::from_le_bytes([w[0], w[1], w[2], w[3]])) }
/// Lower the MSS option of a TCP SYN in an Ethernet frame to `mss`, keeping the checksum right
/// (RFC 1624 incremental update).
fn clamp_mss(frame: &mut [u8], mss: u16) {
    if frame.len() < 34 || frame[12..14] != [8, 0] || frame[23] != 6 { return; }
    let ip = 14 + 4 * (frame[14] & 0xf) as usize;
    if frame.len() < ip + 20 || frame[ip + 13] & 0x02 == 0 { return; }
    let end = (ip + 4 * (frame[ip + 12] >> 4) as usize).min(frame.len());
    let mut i = ip + 20;
    while i + 1 < end {
        match frame[i] {
            0 => break,
            1 => { i += 1; continue; }
            2 if frame[i + 1] == 4 && i + 4 <= end => {
                let old = u16::from_be_bytes([frame[i + 2], frame[i + 3]]);
                if old <= mss { return; }
                frame[i + 2..i + 4].copy_from_slice(&mss.to_be_bytes());
                let ck = u16::from_be_bytes([frame[ip + 16], frame[ip + 17]]);
                let mut sum = u32::from(!ck) + u32::from(!old) + u32::from(mss);
                while sum > 0xffff { sum = (sum & 0xffff) + (sum >> 16); }
                frame[ip + 16..ip + 18].copy_from_slice(&(!(sum as u16)).to_be_bytes());
                return;
            }
            _ => { let l = frame[i + 1] as usize; if l < 2 { break; } i += l; }
        }
    }
}

fn string_descriptor(s: &str) -> Vec<u8> {
    let mut d = vec![0, 3];
    for u in s.encode_utf16() { d.extend_from_slice(&u.to_le_bytes()); }
    d[0] = d.len() as u8;
    d
}

/// The device descriptor (USB 2.0 §9.6.1): USB 2.0, composite with IADs (EFh/02h/01h),
/// bMaxPacketSize0 64, one configuration; bcdDevice made up.
fn device_descriptor() -> Vec<u8> {
    let mut d = vec![18, 1, 0x00, 0x02, 0xef, 0x02, 0x01, EP0_MPS as u8];
    d.extend_from_slice(&VID.to_le_bytes());
    d.extend_from_slice(&PID.to_le_bytes());
    d.extend_from_slice(&[0x18, 0x03, 1, 2, 3, 1]);
    d
}

/// The configuration descriptor with the RNDIS function as Espressif's documentation lists it.
fn configuration_descriptor() -> Vec<u8> {
    let mut d = vec![
        9, 2, 0, 0, 2, 1, 4, 0xa0, 250,                        // 2 interfaces, bus powered, 500 mA (made up)
        8, 11, 0, 2, 0xe0, 0x01, 0x03, 5,                      // IAD: interfaces 0-1, RNDIS
        9, 4, 0, 0, 1, 0xe0, 0x01, 0x03, 5,                    // interface 0: control
        7, 5, 0x80 | EP_NOTIFY, 3, 16, 0, 16,                  // interrupt IN, 16 bytes, every 16 ms
        9, 4, 1, 0, 2, 0x0a, 0x00, 0x00, 5,                    // interface 1: data
        7, 5, 0x80 | EP_IN, 2, BULK_MPS as u8, 0, 0,           // bulk IN
        7, 5, EP_OUT, 2, BULK_MPS as u8, 0, 0,                 // bulk OUT
    ];
    let total = d.len() as u16;
    d[2..4].copy_from_slice(&total.to_le_bytes());
    d
}

/// The RNDIS function behind endpoint 0's class requests and endpoints 5, 6 and 7.
#[derive(emu_snap::Snap)]
struct Function {
    /// RNDIS_INITIALIZED after INITIALIZE, data flows once the packet filter is non-zero
    initialized: bool,
    filter: u32,
    /// completions waiting for GET_ENCAPSULATED_RESPONSE, and RESPONSE_AVAILABLE notifications
    /// not sent yet
    responses: VecDeque<Vec<u8>>,
    notifications: u32,
    /// bytes of the bulk OUT stream not yet a whole message
    rx: Vec<u8>,
    /// PACKET_MSGs for the bulk IN endpoint; how much of the first has gone; a zero-length
    /// packet is due to end a transfer
    tx: VecDeque<Vec<u8>>,
    tx_sent: usize,
    tx_zlp: bool,
    net: VirtualNet,
    now_us: u64,
    last_poll_us: u64,
    debug: bool,
    frames_in: u64,
    frames_out: u64,
    dropped: u64,
    messages: u64,
}

impl Function {
    fn reset(&mut self) {
        self.initialized = false; self.filter = 0;
        self.responses.clear(); self.notifications = 0;
        self.rx.clear(); self.tx.clear(); self.tx_sent = 0; self.tx_zlp = false;
    }
    fn data_on(&self) -> bool { self.initialized && self.filter != 0 }
    fn respond(&mut self, r: Vec<u8>) { self.responses.push_back(r); self.notifications += 1; }

    /// An RNDIS control message (rndis.c rndis_msg_parser).
    fn message(&mut self, m: &[u8]) {
        self.messages += 1;
        let (kind, id) = (word(m, 0), word(m, 8));
        if self.debug { eprintln!("[rndis] message {kind:#x} id {id}"); }
        match kind {
            MSG_INIT => {
                self.initialized = true;
                let max_transfer = MTU + 14 + PACKET_HEADER as u32 + 22;
                self.respond(le(&[MSG_INIT | COMPLETION, 52, id, STATUS_SUCCESS, 1, 0, DF_CONNECTIONLESS, MEDIUM_802_3, 1, max_transfer, 0, 0, 0]));
            }
            MSG_HALT => { self.initialized = false; self.filter = 0; }
            MSG_QUERY => {
                let oid = word(m, 12);
                let r = match self.query(oid) {
                    Some(info) => { let mut r = le(&[MSG_QUERY | COMPLETION, 24 + info.len() as u32, id, STATUS_SUCCESS, info.len() as u32, 16]); r.extend(info); r }
                    None => le(&[MSG_QUERY | COMPLETION, 24, id, STATUS_NOT_SUPPORTED, 0, 0]),
                };
                if self.debug { eprintln!("[rndis] query {oid:#010x}: {} bytes", r.len() - 24); }
                self.respond(r);
            }
            MSG_SET => {
                let (oid, len, off) = (word(m, 12), word(m, 16) as usize, word(m, 20) as usize);
                let info = m.get(8 + off..8 + off + len).unwrap_or_default();
                let ok = match oid {
                    OID_GEN_CURRENT_PACKET_FILTER => { self.filter = word(info, 0); if self.debug { eprintln!("[rndis] packet filter {:#x}", self.filter); } true }
                    OID_802_3_MULTICAST_LIST => true,
                    _ => false,
                };
                self.respond(le(&[MSG_SET | COMPLETION, 16, id, if ok { STATUS_SUCCESS } else { STATUS_NOT_SUPPORTED }]));
            }
            MSG_RESET => {
                self.responses.clear();
                self.respond(le(&[MSG_RESET | COMPLETION, 16, STATUS_SUCCESS, 1]));
            }
            MSG_KEEPALIVE => self.respond(le(&[MSG_KEEPALIVE | COMPLETION, 16, id, STATUS_SUCCESS])),
            _ => {}
        }
    }

    /// The information buffer of a QUERY (rndis.c gen_ndis_query_resp); `None`: not supported.
    fn query(&self, oid: u32) -> Option<Vec<u8>> {
        Some(match oid {
            OID_GEN_SUPPORTED_LIST => le(&SUPPORTED),
            OID_GEN_HARDWARE_STATUS | OID_GEN_PHYSICAL_MEDIUM | OID_802_3_MAC_OPTIONS => le(&[0]),
            OID_GEN_MEDIA_SUPPORTED | OID_GEN_MEDIA_IN_USE => le(&[MEDIUM_802_3]),
            OID_GEN_MAXIMUM_FRAME_SIZE | OID_GEN_TRANSMIT_BLOCK_SIZE | OID_GEN_RECEIVE_BLOCK_SIZE => le(&[MTU]),
            OID_GEN_LINK_SPEED => le(&[LINK_SPEED]),
            OID_GEN_VENDOR_ID => le(&[u32::from(VID)]),
            OID_GEN_VENDOR_DESCRIPTION => MANUFACTURER.as_bytes().to_vec(),
            OID_GEN_VENDOR_DRIVER_VERSION => le(&[1]),
            OID_GEN_CURRENT_PACKET_FILTER => le(&[self.filter]),
            OID_GEN_MAXIMUM_TOTAL_SIZE => le(&[MAX_TOTAL_SIZE]),
            OID_GEN_MEDIA_CONNECT_STATUS => le(&[MEDIA_CONNECTED]),
            OID_GEN_XMIT_OK => le(&[self.frames_out as u32]),
            OID_GEN_RCV_OK => le(&[self.frames_in as u32]),
            OID_GEN_XMIT_ERROR | OID_GEN_RCV_ERROR | OID_802_3_RCV_ERROR_ALIGNMENT | OID_802_3_XMIT_ONE_COLLISION | OID_802_3_XMIT_MORE_COLLISIONS => le(&[0]),
            OID_GEN_RCV_NO_BUFFER => le(&[self.dropped as u32]),
            OID_802_3_PERMANENT_ADDRESS | OID_802_3_CURRENT_ADDRESS => HOST_MAC.to_vec(),
            OID_802_3_MULTICAST_LIST => le(&[0xe000_0000]),
            OID_802_3_MAXIMUM_LIST_SIZE => le(&[1]),
            _ => return None,
        })
    }

    /// An Ethernet frame for the host, as a PACKET_MSG (rndis.c rndis_add_hdr).
    fn send_frame(&mut self, frame: &[u8]) {
        if self.tx.len() >= TX_QUEUE { self.dropped += 1; return; }
        let mut frame = frame.to_vec();
        clamp_mss(&mut frame, WAN_MSS);
        let frame = &frame[..];
        let mut m = le(&[MSG_PACKET, (PACKET_HEADER + frame.len()) as u32, 36, frame.len() as u32, 0, 0, 0, 0, 0, 0, 0]);
        m.extend_from_slice(frame);
        self.frames_out += 1;
        self.tx.push_back(m);
    }

    /// Bytes of a bulk OUT transfer: whole messages are taken out as they complete.
    fn bulk_out(&mut self, data: &[u8]) {
        self.rx.extend_from_slice(data);
        while self.rx.len() >= 8 {
            let (kind, len) = (word(&self.rx, 0), word(&self.rx, 4) as usize);
            if !(8..=0x4000).contains(&len) { self.rx.clear(); break; }
            if self.rx.len() < len { break; }
            let m: Vec<u8> = self.rx.drain(..len).collect();
            if kind != MSG_PACKET { continue; }
            let (off, n) = (word(&m, 8) as usize, word(&m, 12) as usize);
            let Some(frame) = m.get(8 + off..8 + off + n) else { continue };
            if !self.data_on() { continue; }
            self.frames_in += 1;
            let mut frame = frame.to_vec();
            clamp_mss(&mut frame, WAN_MSS);
            let now = self.now_us;
            for reply in self.net.handle(&frame, now) { self.send_frame(&reply); }
        }
    }

    /// The next packet of the bulk IN endpoint.
    fn bulk_in(&mut self) -> Result<Vec<u8>, Handshake> {
        if self.tx_zlp { self.tx_zlp = false; return Ok(Vec::new()); }
        let Some(m) = self.tx.front() else { return Err(Handshake::Nak) };
        let n = (m.len() - self.tx_sent).min(BULK_MPS);
        let p = m[self.tx_sent..self.tx_sent + n].to_vec();
        self.tx_sent += n;
        if self.tx_sent == m.len() {
            self.tx_zlp = n == BULK_MPS;
            self.tx.pop_front();
            self.tx_sent = 0;
        }
        Ok(p)
    }

    fn clock(&mut self, now_us: u64) {
        self.now_us = now_us;
        if self.data_on() && now_us >= self.last_poll_us + POLL_US {
            self.last_poll_us = now_us;
            for f in self.net.poll(now_us) { self.send_frame(&f); }
        }
    }
}

impl Requests for Function {
    fn descriptor(&self, kind: u8, index: u8, _lang: u16) -> Option<Vec<u8>> {
        match (kind, index) {
            (1, 0) => Some(device_descriptor()),
            (2, 0) => Some(configuration_descriptor()),
            (3, 0) => Some(vec![4, 3, 0x09, 0x04]),
            (3, 1) => Some(string_descriptor(MANUFACTURER)),
            (3, 2) => Some(string_descriptor(PRODUCT)),
            (3, 3) => Some(string_descriptor(SERIAL)),
            (3, 4) => Some(string_descriptor("Configuration")),
            (3, 5) => Some(string_descriptor(FUNCTION)),
            _ => None,
        }
    }
    fn set_configuration(&mut self, value: u8) -> bool {
        if value > 1 { return false; }
        self.reset();
        true
    }
    fn set_interface(&mut self, interface: u16, alternate: u16) -> bool { interface <= 1 && alternate == 0 }
    /// GET_ENCAPSULATED_RESPONSE (CDC 1.1 §6.2.2) to the control interface: the oldest
    /// completion; none queued STALLs (f_rndis.c rndis_setup).
    fn request_in(&mut self, s: &Setup) -> Option<Vec<u8>> {
        if s.request_type != 0xa1 || s.request != 0x01 || s.index != 0 { return None; }
        self.responses.pop_front()
    }
    /// SEND_ENCAPSULATED_COMMAND (CDC 1.1 §6.2.1): an RNDIS control message.
    fn request_out(&mut self, s: &Setup, data: &[u8]) -> bool {
        if s.request_type != 0x21 || s.request != 0x00 || s.index != 0 { return false; }
        self.message(data);
        true
    }
}

#[derive(emu_snap::Snap)]
pub struct Rndis4g {
    powered: bool,
    pipe: ControlPipe,
    f: Function,
}
impl Default for Rndis4g { fn default() -> Self { Self::new() } }

impl Rndis4g {
    pub fn new() -> Self {
        Rndis4g {
            powered: true,
            pipe: ControlPipe::new(EP0_MPS),
            f: Function { initialized: false, filter: 0, responses: VecDeque::new(), notifications: 0, rx: Vec::new(), tx: VecDeque::new(), tx_sent: 0, tx_zlp: false,
                          net: VirtualNet::new(false), now_us: 0, last_poll_us: 0, debug: false, frames_in: 0, frames_out: 0, dropped: 0, messages: 0 },
        }
    }
    fn here(&self, addr: u8) -> bool { self.powered && self.pipe.addressed(addr) }
}

impl UsbPort for Rndis4g {
    fn attached(&self) -> bool { self.powered }
    fn reset_begin(&mut self) { self.pipe.reset(); self.f.reset(); }
    fn reset_end(&mut self) {}
    fn sof(&mut self, _frame: u16) {}
    fn idle(&mut self) {}
    fn setup(&mut self, addr: u8, packet: [u8; 8]) -> Handshake {
        if !self.here(addr) { return Handshake::Timeout; }
        self.pipe.setup(packet, &mut self.f)
    }
    fn out(&mut self, addr: u8, ep: u8, data: &[u8]) -> Handshake {
        if !self.here(addr) { return Handshake::Timeout; }
        match ep {
            0 => self.pipe.out(data, &mut self.f),
            EP_OUT if self.pipe.configured() => { self.f.bulk_out(data); Handshake::Ack }
            _ => Handshake::Stall,
        }
    }
    fn input(&mut self, addr: u8, ep: u8) -> Result<Vec<u8>, Handshake> {
        if !self.here(addr) { return Err(Handshake::Timeout); }
        match ep {
            0 => self.pipe.input(),
            // RESPONSE_AVAILABLE (f_rndis.c rndis_response_available)
            EP_NOTIFY if self.pipe.configured() => {
                if self.f.notifications == 0 { return Err(Handshake::Nak); }
                self.f.notifications -= 1;
                Ok(le(&[1, 0]))
            }
            EP_IN if self.pipe.configured() => self.f.bulk_in(),
            _ => Err(Handshake::Stall),
        }
    }
    fn clock(&mut self, now_us: u64) { if self.powered { self.f.clock(now_us); } }
}

impl UsbPart for Rndis4g {
    fn set_powered(&mut self, on: bool) {
        if on == self.powered { return; }
        self.powered = on;
        self.pipe.reset();
        self.f.reset();
    }
    fn network(&mut self) -> Option<&mut VirtualNet> { Some(&mut self.f.net) }
    fn set_debug(&mut self, on: bool) { self.f.debug = on; }
    fn summary(&self) -> String {
        format!("RNDIS 4G dongle: {}, {} control messages, {} frames in, {} out, {} dropped; its network: {} DHCP leases, {} DNS answers, {} TCP refused",
                if self.f.data_on() { "data path up" } else if self.pipe.configured() { "configured" } else { "not configured" },
                self.f.messages, self.f.frames_in, self.f.frames_out, self.f.dropped, self.f.net.dhcp_acks, self.f.net.dns_answers, self.f.net.tcp_rejects)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A control transfer on endpoint 0 of address `a`: the data stage's bytes for an IN request.
    fn control(d: &mut Rndis4g, a: u8, setup: [u8; 8], out: &[u8]) -> Result<Vec<u8>, Handshake> {
        assert_eq!(d.setup(a, setup), Handshake::Ack);
        if setup[0] & 0x80 != 0 {
            let mut data = Vec::new();
            loop { let p = d.input(a, 0)?; let n = p.len(); data.extend(p); if n < EP0_MPS { break; } }
            assert_eq!(d.out(a, 0, &[]), Handshake::Ack);
            Ok(data)
        } else {
            for c in out.chunks(EP0_MPS) { assert_eq!(d.out(a, 0, c), Handshake::Ack); }
            d.input(a, 0)
        }
    }
    fn enumerated() -> Rndis4g {
        let mut d = Rndis4g::new();
        d.reset_begin(); d.reset_end();
        let dev = control(&mut d, 0, [0x80, 6, 0, 1, 0, 0, 64, 0], &[]).unwrap();
        assert_eq!((dev[4], dev[5], dev[6]), (0xef, 2, 1));
        assert_eq!(u16::from_le_bytes([dev[8], dev[9]]), VID);
        control(&mut d, 0, [0, 5, 1, 0, 0, 0, 0, 0], &[]).unwrap();
        let cfg = control(&mut d, 1, [0x80, 6, 0, 2, 0, 0, 0, 1], &[]).unwrap();
        assert_eq!(cfg.len(), u16::from_le_bytes([cfg[2], cfg[3]]) as usize);
        assert_eq!(&cfg[9..17], &[8, 11, 0, 2, 0xe0, 1, 3, 5], "the RNDIS IAD iot_usbh_rndis looks for");
        control(&mut d, 1, [0, 9, 1, 0, 0, 0, 0, 0], &[]).unwrap();
        d
    }
    /// An RNDIS message and its completion, as iot_usbh_rndis sends and fetches them.
    fn command(d: &mut Rndis4g, msg: &[u8]) -> Vec<u8> {
        let n = msg.len() as u16;
        control(d, 1, [0x21, 0, 0, 0, 0, 0, n as u8, (n >> 8) as u8], msg).unwrap();
        assert_eq!(d.input(1, EP_NOTIFY), Ok(vec![1, 0, 0, 0, 0, 0, 0, 0]), "RESPONSE_AVAILABLE");
        control(d, 1, [0xa1, 1, 0, 0, 0, 0, 0, 1], &[]).unwrap()
    }

    #[test]
    fn initialize_query_and_set_as_iot_usbh_rndis_does() {
        let mut d = enumerated();
        let r = command(&mut d, &le(&[MSG_INIT, 24, 0, 1, 0, 0x4000]));
        assert_eq!((word(&r, 0), word(&r, 4), word(&r, 12), word(&r, 32)), (MSG_INIT | COMPLETION, 52, 0, 1));
        // the driver sends a query 4 bytes shorter than its MessageLength says (it sizes it as
        // an INITIALIZE message): the OID is in the first 16 bytes all the same
        let mut q = le(&[MSG_QUERY, 28, 1, OID_GEN_SUPPORTED_LIST, 0, 20]);
        q.truncate(24);
        let r = command(&mut d, &q);
        assert_eq!((word(&r, 12), word(&r, 16), word(&r, 20)), (STATUS_SUCCESS, 4 * SUPPORTED.len() as u32, 16));
        let r = command(&mut d, &le(&[MSG_QUERY, 34, 2, OID_802_3_CURRENT_ADDRESS, 6, 20, 0]));
        assert_eq!(&r[24..30], &HOST_MAC);
        let r = command(&mut d, &le(&[MSG_QUERY, 28, 3, 0x0001_0203, 0, 20, 0]));
        assert_eq!(word(&r, 12), STATUS_NOT_SUPPORTED);
        assert!(!d.f.data_on());
        let r = command(&mut d, &le(&[MSG_SET, 32, 4, OID_GEN_CURRENT_PACKET_FILTER, 4, 20, 0, 0x0f]));
        assert_eq!((word(&r, 0), word(&r, 12)), (MSG_SET | COMPLETION, STATUS_SUCCESS));
        assert!(d.f.data_on());
        assert_eq!(control(&mut d, 1, [0xa1, 1, 0, 0, 0, 0, 0, 1], &[]), Err(Handshake::Stall), "nothing queued");
    }

    #[test]
    fn dhcp_through_packet_messages_on_the_bulk_endpoints() {
        let mut d = enumerated();
        command(&mut d, &le(&[MSG_INIT, 24, 0, 1, 0, 0x4000]));
        command(&mut d, &le(&[MSG_SET, 32, 1, OID_GEN_CURRENT_PACKET_FILTER, 4, 20, 0, 0x0f]));
        assert_eq!(d.input(1, EP_IN), Err(Handshake::Nak));
        // a DHCP DISCOVER from the host's MAC, wrapped in a PACKET_MSG
        let mut bootp = vec![0u8; 240];
        bootp[0] = 1; bootp[1] = 1; bootp[2] = 6; bootp[28..34].copy_from_slice(&HOST_MAC); bootp[236..240].copy_from_slice(&[0x63, 0x82, 0x53, 0x63]);
        bootp.extend_from_slice(&[53, 1, 1, 255]);
        let mut udp = vec![0, 68, 0, 67]; udp.extend(((8 + bootp.len()) as u16).to_be_bytes()); udp.extend([0, 0]); udp.extend(&bootp);
        let mut ip = vec![0x45, 0, 0, 0, 0, 0, 0, 0, 64, 17, 0, 0, 0, 0, 0, 0, 255, 255, 255, 255];
        let total = (20 + udp.len()) as u16; ip[2..4].copy_from_slice(&total.to_be_bytes());
        let sum = ip.chunks(2).map(|w| u32::from(w[0]) << 8 | u32::from(w[1])).sum::<u32>();
        let check = !((sum & 0xffff) + (sum >> 16)) as u16; ip[10..12].copy_from_slice(&check.to_be_bytes()); ip.extend(&udp);
        let mut eth = vec![0xff; 6]; eth.extend(HOST_MAC); eth.extend([8, 0]); eth.extend(ip);
        let mut m = le(&[MSG_PACKET, (PACKET_HEADER + eth.len()) as u32, 36, eth.len() as u32, 0, 0, 0, 0, 0, 0, 0]);
        m.extend(&eth);
        for c in m.chunks(BULK_MPS) { assert_eq!(d.out(1, EP_OUT, c), Handshake::Ack); }
        let mut reply = Vec::new();
        loop { let p = d.input(1, EP_IN).unwrap(); let n = p.len(); reply.extend(p); if n < BULK_MPS { break; } }
        assert_eq!(word(&reply, 0), MSG_PACKET);
        assert_eq!(reply.len(), word(&reply, 4) as usize);
        assert_eq!(word(&reply, 8), 36);
        assert_eq!(&reply[44..50], &HOST_MAC, "an OFFER to the host's MAC");
    }

    #[test]
    fn a_message_filling_its_last_packet_ends_with_a_zero_length_one() {
        let mut d = enumerated();
        d.f.send_frame(&[0u8; 2 * BULK_MPS - PACKET_HEADER]);
        assert_eq!(d.input(1, EP_IN).unwrap().len(), BULK_MPS);
        assert_eq!(d.input(1, EP_IN).unwrap().len(), BULK_MPS);
        assert_eq!(d.input(1, EP_IN), Ok(Vec::new()));
        assert_eq!(d.input(1, EP_IN), Err(Handshake::Nak));
    }

    #[test]
    fn the_mss_of_syns_is_clamped_with_a_correct_checksum() {
        // a SYN 10.0.2.15:1000 -> 10.0.2.2:80 with MSS 1440 and a valid checksum
        let mut f = vec![0u8; 14]; f[12] = 8;
        let ip = [0x45, 0, 0, 44, 0, 0, 0, 0, 64, 6, 0, 0, 10, 0, 2, 15, 10, 0, 2, 2];
        let mut tcp = vec![0x03, 0xe8, 0, 80, 0, 0, 0, 1, 0, 0, 0, 0, 0x60, 0x02, 0x16, 0xd0, 0, 0, 0, 0, 2, 4, 0x05, 0xa0];
        let sum = |seg: &[u8]| {
            let mut s: u32 = 6 + seg.len() as u32;
            for c in [&ip[12..20], seg].concat().chunks(2) { s += u32::from(u16::from_be_bytes([c[0], *c.get(1).unwrap_or(&0)])); }
            while s > 0xffff { s = (s & 0xffff) + (s >> 16); }
            !(s as u16)
        };
        let ck = sum(&tcp); tcp[16..18].copy_from_slice(&ck.to_be_bytes());
        f.extend(ip); f.extend(&tcp);
        clamp_mss(&mut f, WAN_MSS);
        assert_eq!(u16::from_be_bytes([f[56], f[57]]), WAN_MSS);
        assert_eq!(sum(&f[34..]), 0, "the checksum still adds up");
    }

    #[test]
    fn unpowered_it_is_not_on_the_bus() {
        let mut d = enumerated();
        d.set_powered(false);
        assert!(!d.attached());
        assert_eq!(d.setup(1, [0x80, 6, 0, 1, 0, 0, 18, 0]), Handshake::Timeout);
    }
}
