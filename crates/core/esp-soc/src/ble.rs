//! A packet-level BLE controller and one virtual peer, independent of the guest CPU.
mod opcodes;
pub mod lc;
pub mod peer;
pub mod vhci;
use opcodes::*;
use std::collections::VecDeque;

/// Complete H4 packets, including the type byte. Time is monotonic guest CPU cycles.
/// `next_deadline` is the next desired service cycle, or None while idle. The machine
/// currently services controllers only at guest adapter polls and script commands;
/// it does not schedule SoC wakeups from this deadline.
/// `advance_to` must drain the link's `to_controller` queue into controller-owned
/// state, even for actions deferred until a later connection event. A Session
/// bounds same-cycle exchanges to 64 rounds; remaining actions wait for the next poll.
pub trait HciController: emu_snap::Snap {
    fn send_h4(&mut self, packet: &[u8]);
    fn poll_h4(&mut self) -> Option<Vec<u8>>;
    fn reset(&mut self);
    fn advance_to(&mut self, cycles: u64);
    fn next_deadline(&self) -> Option<u64>;
    /// Exchange with the world's BLE peers up to `now_us`: advertising reports while scanning,
    /// the device's advertising, the link to the central.
    fn air_step(&mut self, _air: &mut dyn world::ble::BleAir, _now_us: u64) {}
}
emu_snap::snap_dyn!(dyn HciController, dyn HciController + Send);

/// Packet-level link boundary. A replacement controller bridges its radio/link to these queues.
pub type Link = std::rc::Rc<std::cell::RefCell<LinkQueues>>;
#[derive(Default, emu_snap::Snap)]
pub struct LinkQueues {
    pub to_peer: VecDeque<LinkEvent>,
    pub to_controller: VecDeque<LinkAction>,
}
#[derive(emu_snap::Snap)]
pub enum LinkEvent {
    Advertising(Vec<u8>, Vec<u8>),
    AdvertisingStopped,
    Scan(bool),
    Connected(bool),
    Disconnected,
    Reset,
    Data(u16, Vec<u8>),
    Invalid(LinkError),
    Unsupported(u16),
}
#[derive(emu_snap::Snap)]
pub enum LinkError {
    H4,
    AclLength,
    AclContinuation,
    L2capLength,
}
#[derive(emu_snap::Snap)]
pub enum LinkAction {
    Connect,
    Advertisement(Vec<u8>, bool),
    Data(u16, Vec<u8>),
}

const HANDLE: u16 = 1;
const ADDRESS: [u8; 6] = [1, 0, 0, 0x49, 0x53, 2];
const PEER: [u8; 6] = [2, 0, 0, 0x49, 0x53, 2];

fn word(b: &[u8]) -> u16 { u16::from_le_bytes([b[0], b[1]]) }
/// No RF, encryption sessions or pairing. One ACL link is enough for the Arduino examples.
/// `send` and `pop_packet` exchange complete H4 packets including the packet-type byte.
#[derive(emu_snap::Snap)]
pub struct Controller {
    packets: VecDeque<Vec<u8>>,
    link: Link,
    cycles: u64,
    advertising: bool,
    adv: Vec<u8>,
    scan_response: Vec<u8>,
    connected: bool,
    active_scan: bool,
    fragments: Vec<u8>,
    random: u64,
    local_name: [u8; 248],
    default_link_policy: u16,
    /// LE scan parameters (interval, window in µs) and the scan in progress
    scan_params: (u64, u64),
    scan: Option<Scan>,
    /// the RSSI of the central the world placed, while connected (READ_RSSI), and since when it
    /// is out of reach
    central_rssi: Option<i8>,
    lost_since_us: Option<u64>,
    /// the advertising PDU last put on the world's air, and the PDU type the host asked for
    aired: Option<Vec<u8>>,
    adv_pdu_type: u8,
    /// the host advertises through the extended commands (Core v5.4 Vol 4 Part E 7.8.53-7.8.61):
    /// the connection it gets is reported with the enhanced event and the set's termination
    ext_adv: bool,
}

/// One advertising report as an HCI event packet: an LE Advertising Report (Core v5.4 Vol 4 Part E
/// 7.7.65.2; `kind` 0 ADV_IND, 1 ADV_DIRECT_IND, 2 ADV_SCAN_IND, 3 ADV_NONCONN_IND, 4 SCAN_RSP),
/// or for a scan started with the extended commands an LE Extended Advertising Report (7.7.65.13)
/// of a legacy PDU: its event type with the legacy bit (0x13, 0x15, 0x12, 0x10, 0x1B), primary
/// PHY 1M, no secondary PHY, SID, TX power, periodic interval or direct address.
fn report(extended: bool, kind: u8, addr_type: u8, addr: &[u8; 6], data: &[u8], rssi_dbm: i8) -> Vec<u8> {
    let mut e = if extended {
        let event_type: u16 = [0x13, 0x15, 0x12, 0x10, 0x1b][kind as usize];
        let mut e = vec![0x0d, 1];
        e.extend_from_slice(&event_type.to_le_bytes());
        e.push(addr_type);
        e.extend_from_slice(addr);
        e.extend_from_slice(&[1, 0, 0xff, 0x7f, rssi_dbm as u8, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        e.push(data.len() as u8);
        e.extend_from_slice(data);
        e
    } else {
        let mut e = vec![2, 1, kind, addr_type];
        e.extend_from_slice(addr);
        e.push(data.len() as u8);
        e.extend_from_slice(data);
        e.push(rssi_dbm as u8);
        e
    };
    let mut p = vec![4, 0x3e, e.len() as u8];
    p.append(&mut e);
    p
}

/// An LE scan, Core v5.4 Vol 6 Part B 4.4.3: every `interval` a window on the next primary
/// advertising channel.
#[derive(emu_snap::Snap)]
struct Scan {
    /// up to when the world was asked
    cursor_us: u64,
    start_us: u64,
    filter_duplicates: bool,
    seen: std::collections::BTreeSet<([u8; 6], u8)>,
    /// started by LE Set Extended Scan Enable: reports are LE Extended Advertising Reports
    extended: bool,
}

/// The receiver's sensitivity for the 1M PHY (the ESP32-S3 datasheet's -97 dBm); a central
/// weaker than this for the supervision timeout drops the link.
const SENSITIVITY_DBM: i8 = -97;
/// The supervision timeout the controller reports in its connection complete event (500 x 10 ms).
const SUPERVISION_US: u64 = 5_000_000;

impl Default for Controller { fn default() -> Self { Self::new(Link::default()) } }
impl Controller {
    pub fn new(link: Link) -> Self {
        Self {
            packets: VecDeque::new(),
            link,
            cycles: 0,
            advertising: false,
            adv: Vec::new(),
            scan_response: Vec::new(),
            connected: false,
            active_scan: false,
            fragments: Vec::new(),
            random: 0x3253_5045_424c_4531,
            local_name: [0; 248],
            default_link_policy: 0,
            scan_params: (10_000, 10_000),
            scan: None,
            central_rssi: None,
            lost_since_us: None,
            aired: None,
            adv_pdu_type: 0, ext_adv: false,
        }
    }
    pub fn pop_packet(&mut self) -> Option<Vec<u8>> { self.packets.pop_front() }
    fn emit(&mut self, event: LinkEvent) { self.link.borrow_mut().to_peer.push_back(event); }
    fn event(&mut self, event: u8, data: &[u8]) {
        let mut p = vec![4, event, data.len() as u8];
        p.extend_from_slice(data);
        self.packets.push_back(p);
    }
    fn complete(&mut self, op: u16, response: &[u8]) {
        let mut p = vec![1, op as u8, (op >> 8) as u8];
        p.extend_from_slice(response);
        self.event(0x0e, &p);
    }
    fn status(&mut self, op: u16, status: u8) { self.event(0x0f, &[status, 1, op as u8, (op >> 8) as u8]); }
    fn l2cap(&mut self, cid: u16, pdu: &[u8]) {
        let len = pdu.len() as u16;
        let mut p = vec![2, HANDLE as u8, 0x20];
        p.extend_from_slice(&(len + 4).to_le_bytes());
        p.extend_from_slice(&len.to_le_bytes());
        p.extend_from_slice(&cid.to_le_bytes());
        p.extend_from_slice(pdu);
        self.packets.push_back(p);
    }
    fn connect(&mut self, guest_central: bool) {
        self.connected = true;
        self.advertising = false;
        if self.ext_adv && !guest_central {
            // LE Enhanced Connection Complete (7.7.65.10), then LE Advertising Set Terminated
            // (7.7.65.18) for set 0: NimBLE's extended GAP learns the connection's set from it
            let mut e = vec![0x0a, 0, HANDLE as u8, 0, 1, 0];
            e.extend_from_slice(&PEER);
            e.extend_from_slice(&[0; 12]);
            e.extend_from_slice(&[24, 0, 0, 0, 0xf4, 1, 0]);
            self.event(0x3e, &e);
            self.event(0x3e, &[0x12, 0, 0, HANDLE as u8, 0, 0]);
        } else {
            let mut e = vec![1, 0, HANDLE as u8, 0, if guest_central { 0 } else { 1 }, 0];
            e.extend_from_slice(&PEER);
            e.extend_from_slice(&[24, 0, 0, 0, 0xf4, 1, 0]);
            self.event(0x3e, &e);
        }
        self.emit(LinkEvent::Connected(guest_central));
    }
    fn advertisement(&mut self) { self.emit(LinkEvent::Advertising(self.adv.clone(), self.scan_response.clone())); }
    pub fn send(&mut self, packet: &[u8]) {
        match packet.first() {
            Some(1) if packet.len() >= 4 => {
                let op = word(&packet[1..]);
                if packet.len() != 4 + packet[3] as usize {
                    self.complete(op, &[0x12]);
                    return;
                }
                self.hci(op, &packet[4..]);
            }
            Some(2) if packet.len() >= 5 => self.acl(packet),
            _ => self.emit(LinkEvent::Invalid(LinkError::H4)),
        }
    }
    fn hci(&mut self, op: u16, p: &[u8]) {
        let expected = match op {
            RESET
            | READ_LOCAL_NAME
            | READ_LOCAL_VERSION
            | READ_LOCAL_COMMANDS
            | READ_LOCAL_FEATURES
            | READ_BUFFER_SIZE
            | READ_BD_ADDR
            | LE_READ_BUFFER_SIZE
            | LE_READ_LOCAL_FEATURES
            | LE_READ_ADVERTISING_TX_POWER
            | LE_CREATE_CONNECTION_CANCEL
            | LE_READ_FILTER_ACCEPT_LIST_SIZE
            | LE_CLEAR_FILTER_ACCEPT_LIST
            | LE_RAND
            | LE_READ_SUPPORTED_STATES
            | ESP_CLEAR_LEGACY_ADVERTISING => Some(0),
            READ_LOCAL_EXTENDED_FEATURES
            | WRITE_SCAN_ENABLE
            | WRITE_SYNCHRONOUS_FLOW_CONTROL_ENABLE
            | WRITE_INQUIRY_MODE
            | WRITE_SIMPLE_PAIRING_MODE
            | WRITE_ERRONEOUS_DATA_REPORTING
            | WRITE_SECURE_CONNECTIONS_HOST_SUPPORT
            | LE_SET_ADVERTISING_ENABLE
            | SET_CONTROLLER_TO_HOST_FLOW_CONTROL
            | ESP_ENABLE_CSA2
            | VENDOR_FD82 => Some(1),
            WRITE_DEFAULT_LINK_POLICY
            | WRITE_CONNECTION_ACCEPT_TIMEOUT
            | WRITE_PAGE_TIMEOUT
            | WRITE_LE_HOST_SUPPORT
            | LE_SET_SCAN_ENABLE
            | LE_READ_CHANNEL_MAP
            | LE_READ_REMOTE_FEATURES
            | READ_RSSI
            | READ_REMOTE_VERSION
            | ESP_UPDATE_ADV_REPORT_FLOW_CONTROL => Some(2),
            DISCONNECT | WRITE_CLASS_OF_DEVICE | VENDOR_FC82 => Some(3),
            ESP_SET_LE_EVENT_MASK => Some(4),
            SET_EVENT_MASK | SET_EVENT_MASK_PAGE_2 | LE_SET_EVENT_MASK => Some(8),
            LE_SET_RANDOM_ADDRESS => Some(6),
            LE_SET_ADVERTISING_PARAMETERS => Some(15),
            LE_SET_ADVERTISING_DATA | LE_SET_SCAN_RESPONSE_DATA | LE_ENCRYPT => Some(32),
            LE_SET_SCAN_PARAMETERS | HOST_BUFFER_SIZE | LE_ADD_FILTER_ACCEPT_LIST | LE_REMOVE_FILTER_ACCEPT_LIST => { Some(7) }
            LE_CREATE_CONNECTION => Some(25),
            LE_CONNECTION_UPDATE => Some(14),
            LE_SET_ADDRESS_RESOLUTION_ENABLE | LE_REMOVE_ADV_SET => Some(1),
            LE_CLEAR_RESOLVING_LIST | LE_READ_RESOLVING_LIST_SIZE => Some(0),
            LE_ADD_RESOLVING_LIST => Some(39),
            LE_REMOVE_RESOLVING_LIST => Some(7),
            LE_SET_RPA_TIMEOUT => Some(2),
            LE_SET_PRIVACY_MODE => Some(8),
            LE_WRITE_SUGGESTED_DEFAULT_DATA_LENGTH => Some(4),
            LE_SET_DEFAULT_PHY => Some(3),
            LE_SET_DATA_LENGTH => Some(6),
            LE_SET_ADV_SET_RANDOM_ADDRESS => Some(7),
            LE_SET_EXT_ADV_PARAMETERS => Some(25),
            LE_READ_MAX_ADV_DATA_LENGTH | LE_READ_NUM_ADV_SETS | LE_CLEAR_ADV_SETS => Some(0),
            WRITE_LOCAL_NAME => Some(248),
            ESP_SET_ADV_REPORT_FLOW_CONTROL | LE_SET_HOST_CHANNEL_CLASSIFICATION => Some(5),
            LE_SET_EXT_SCAN_ENABLE => Some(6),
            // own address type, filter policy, PHYs, then type, interval and window per PHY
            LE_SET_EXT_SCAN_PARAMETERS => p.get(2).map(|phys| 3 + 5 * phys.count_ones() as usize),
            HOST_COMPLETED_PACKETS => p.first().map(|n| 1 + 4 * *n as usize),
            _ => None,
        };
        if expected.is_some_and(|n| n != p.len()) || (op == HOST_COMPLETED_PACKETS && p.is_empty()) {
            self.complete(op, &[0x12]);
            return;
        }
        match op {
            RESET => {
                self.advertising = false;
                self.connected = false;
                self.emit(LinkEvent::Reset);
                self.fragments.clear();
                self.adv.clear();
                self.scan_response.clear();
                self.active_scan = false;
                self.packets.clear();
                self.complete(op, &[0]);
            }
            WRITE_DEFAULT_LINK_POLICY => {
                self.default_link_policy = word(p);
                self.complete(op, &[0]);
            }
            WRITE_LOCAL_NAME => {
                self.local_name.copy_from_slice(p);
                self.complete(op, &[0]);
            }
            READ_LOCAL_NAME => {
                let mut response = vec![0];
                response.extend_from_slice(&self.local_name);
                self.complete(op, &response);
            }
            READ_LOCAL_VERSION => self.complete(op, &[0, 8, 0, 0, 8, 0xff, 0xff, 0, 0]),
            READ_LOCAL_COMMANDS => {
                let mut commands = [0u8; 65];
                // Bluetooth Core Vol 4, Part E, 6.27. One status byte precedes the bitfield.
                for (octet, bits) in [
                    (0, 0x20),
                    (2, 0x80),
                    (5, 0xd0),
                    (7, 0xab),
                    (10, 0xf0),
                    (14, 0xf8),
                    (15, 0x22),
                    (18, 8),
                    (22, 4),
                    (25, 0xf7),
                    (26, 0xff),
                    (27, 0xff),
                    (28, 8),
                ] { commands[octet + 1] = bits; }
                self.complete(op, &commands);
            }
            READ_LOCAL_FEATURES => self.complete(op, &[0, 0, 0, 0, 0, 0x40, 0, 0, 0x80]),
            READ_LOCAL_EXTENDED_FEATURES => {
                if p[0] > 1 {
                    self.complete(op, &[0x12]);
                    return;
                }
                let mut out = vec![0, p[0], 1];
                out.extend_from_slice(if p[0] == 0 {
                    &[0, 0, 0, 0, 0x40, 0, 0, 0x80]
                } else {
                    &[2, 0, 0, 0, 0, 0, 0, 0]
                });
                self.complete(op, &out);
            }
            READ_BUFFER_SIZE => self.complete(op, &[0, 0xfb, 0, 0, 8, 0, 0, 0]),
            READ_BD_ADDR => {
                let mut v = vec![0];
                v.extend_from_slice(&ADDRESS);
                self.complete(op, &v);
            }
            LE_READ_BUFFER_SIZE => self.complete(op, &[0, 0xfb, 0, 8]),
            LE_READ_LOCAL_FEATURES => self.complete(op, &[0; 9]),
            LE_READ_ADVERTISING_TX_POWER => self.complete(op, &[0, 0]),
            LE_READ_FILTER_ACCEPT_LIST_SIZE => self.complete(op, &[0, 8]),
            LE_READ_SUPPORTED_STATES => self.complete(op, &[0, 0xff, 0x07, 0, 0, 0, 0, 0, 0]),
            LE_SET_ADDRESS_RESOLUTION_ENABLE | LE_SET_ADV_SET_RANDOM_ADDRESS | LE_REMOVE_ADV_SET | LE_CLEAR_ADV_SETS => self.complete(op, &[0]),
            LE_READ_MAX_ADV_DATA_LENGTH => self.complete(op, &[0, 251, 0]),
            // the resolving list, data length and PHY preferences: accepted (no privacy, one PHY)
            LE_CLEAR_RESOLVING_LIST | LE_ADD_RESOLVING_LIST | LE_REMOVE_RESOLVING_LIST | LE_SET_RPA_TIMEOUT
            | LE_SET_PRIVACY_MODE | LE_WRITE_SUGGESTED_DEFAULT_DATA_LENGTH | LE_SET_DEFAULT_PHY => self.complete(op, &[0]),
            LE_READ_RESOLVING_LIST_SIZE => self.complete(op, &[0, 8]),
            LE_SET_DATA_LENGTH => self.complete(op, &[0, p[0], p[1]]),
            LE_READ_NUM_ADV_SETS => self.complete(op, &[0, 1]),
            LE_SET_EXT_ADV_PARAMETERS => {
                // Advertising_Event_Properties: connectable (bit 0), scannable (1), directed (2);
                // an extended (non-legacy) set goes on the air as the legacy PDU of its kind
                // (**guess**: the world's receivers have no secondary channels)
                self.ext_adv = true;
                let props = word(&p[1..]);
                self.adv_pdu_type = match props & 0x07 { 0x3 | 0x1 => 0, 0x2 => 6, 0x5 | 0x4 => 1, _ => 2 };
                self.complete(op, &[0, 0]);
            }
            LE_SET_EXT_ADV_DATA | LE_SET_EXT_SCAN_RESPONSE_DATA => {
                // Advertising_Handle, Operation (3: complete), Fragment_Preference, length, data
                if p.len() < 4 || p.len() != 4 + p[3] as usize { self.complete(op, &[0x12]); return; }
                let data = p[4..].to_vec();
                if op == LE_SET_EXT_ADV_DATA { self.adv = data; } else { self.scan_response = data; }
                self.complete(op, &[0]);
                if self.advertising { self.advertisement(); }
            }
            LE_SET_EXT_ADV_ENABLE => {
                if p.len() < 2 || p[0] > 1 { self.complete(op, &[0x12]); return; }
                self.ext_adv = true;
                self.advertising = p[0] == 1;
                self.complete(op, &[0]);
                if self.advertising { self.advertisement(); } else { self.emit(LinkEvent::AdvertisingStopped); }
            }
            LE_SET_ADVERTISING_DATA | LE_SET_SCAN_RESPONSE_DATA => {
                if p[0] > 31 {
                    self.complete(op, &[0x12]);
                    return;
                }
                let data = p[1..1 + p[0] as usize].to_vec();
                if op == LE_SET_ADVERTISING_DATA {
                    self.adv = data;
                } else { self.scan_response = data; }
                self.complete(op, &[0]);
                if self.advertising { self.advertisement(); }
            }
            LE_SET_ADVERTISING_ENABLE => {
                if p[0] > 1 {
                    self.complete(op, &[0x12]);
                    return;
                }
                self.advertising = p[0] == 1;
                self.complete(op, &[0]);
                if self.advertising {
                    self.advertisement();
                } else { self.emit(LinkEvent::AdvertisingStopped); }
            }
            LE_SET_SCAN_PARAMETERS => {
                if p[0] > 1 {
                    self.complete(op, &[0x12]);
                    return;
                }
                self.active_scan = p[0] == 1;
                // interval and window in 0.625 ms units
                self.scan_params = (word(&p[1..]) as u64 * 625, word(&p[3..]) as u64 * 625);
                self.complete(op, &[0]);
            }
            LE_SET_SCAN_ENABLE => {
                if p[0] > 1 || p[1] > 1 {
                    self.complete(op, &[0x12]);
                    return;
                }
                self.complete(op, &[0]);
                if p[0] == 1 {
                    // the start is set at the next world step, in its time
                    self.scan = Some(Scan { cursor_us: u64::MAX, start_us: 0, filter_duplicates: p[1] == 1, seen: Default::default(), extended: false });
                    self.emit(LinkEvent::Scan(self.active_scan));
                } else { self.scan = None; }
            }
            // Core v5.4 Vol 4 Part E 7.8.64: the 1M PHY's parameters (the coded PHY's are kept
            // only as accepted: the world's advertisers are on 1M)
            LE_SET_EXT_SCAN_PARAMETERS => {
                if p[2] & 1 == 0 || p[3] > 1 {
                    self.complete(op, &[0x12]);
                    return;
                }
                self.active_scan = p[3] == 1;
                self.scan_params = (word(&p[4..]) as u64 * 625, word(&p[6..]) as u64 * 625);
                self.complete(op, &[0]);
            }
            // 7.8.65: enable, filter duplicates (2: per period, taken as 1), duration, period
            // (the scan runs until disabled: a **guess** that the host's duration 0 is what it asks)
            LE_SET_EXT_SCAN_ENABLE => {
                if p[0] > 1 || p[1] > 2 {
                    self.complete(op, &[0x12]);
                    return;
                }
                self.complete(op, &[0]);
                if p[0] == 1 {
                    self.scan = Some(Scan { cursor_us: u64::MAX, start_us: 0, filter_duplicates: p[1] != 0, seen: Default::default(), extended: true });
                    self.emit(LinkEvent::Scan(self.active_scan));
                } else { self.scan = None; }
            }
            LE_CREATE_CONNECTION => {
                if p[4] != 0 || p[5] != 0 || p[6..12] != PEER {
                    self.status(op, 0x12);
                    return;
                }
                self.status(op, if self.connected { 0x0c } else { 0 });
                if !self.connected { self.connect(true); }
            }
            DISCONNECT => {
                if !self.connected || word(p) != HANDLE {
                    self.status(op, 2);
                    return;
                }
                self.status(op, 0);
                self.event(5, &[0, HANDLE as u8, 0, p[2]]);
                self.connected = false;
                self.fragments.clear();
                self.emit(LinkEvent::Disconnected);
            }
            LE_READ_CHANNEL_MAP => self.complete(op, &[0, p[0], p[1], 0xff, 0xff, 0xff, 0xff, 0x1f]),
            LE_READ_REMOTE_FEATURES => {
                self.status(op, 0);
                self.event(0x3e, &[4, 0, HANDLE as u8, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            }
            READ_REMOTE_VERSION => {
                self.status(op, 0);
                self.event(0x0c, &[0, HANDLE as u8, 0, 8, 0xff, 0xff, 0, 0]);
            }
            LE_CONNECTION_UPDATE => {
                self.status(op, 0);
                let mut e = vec![3, 0, HANDLE as u8, 0];
                e.extend_from_slice(&p[2..4]);
                e.extend_from_slice(&p[6..10]);
                self.event(0x3e, &e);
            }
            LE_ENCRYPT => {
                let mut key: [u8; 16] = p[..16].try_into().unwrap();
                key.reverse();
                let mut data: [u8; 16] = p[16..].try_into().unwrap();
                data.reverse();
                let mut encrypted = esp_periph::crypto::aes128_encrypt_block(&key, &data);
                encrypted.reverse();
                let mut response = vec![0];
                response.extend_from_slice(&encrypted);
                self.complete(op, &response);
            }
            LE_SET_ADVERTISING_PARAMETERS => {
                // Advertising_Type: ADV_IND, ADV_DIRECT_IND (high duty), ADV_SCAN_IND, ADV_NONCONN_IND, ADV_DIRECT_IND (low duty)
                self.adv_pdu_type = match p[4] { 1 | 4 => 1, 2 => 6, 3 => 2, _ => 0 };
                self.complete(op, &[0]);
            }
            LE_RAND => {
                // repeatable bytes for unpaired fixtures, never a cryptographic entropy source.
                self.random ^= self.random << 13;
                self.random ^= self.random >> 7;
                self.random ^= self.random << 17;
                let mut response = vec![0];
                response.extend_from_slice(&self.random.to_le_bytes());
                self.complete(op, &response);
            }
            READ_RSSI => self.complete(op, &[0, p[0], p[1], self.central_rssi.unwrap_or(-35) as u8]),
            HOST_COMPLETED_PACKETS => {} // Host Number Of Completed Packets has no completion event.
            SET_EVENT_MASK
            | WRITE_CONNECTION_ACCEPT_TIMEOUT
            | WRITE_PAGE_TIMEOUT
            | WRITE_SCAN_ENABLE
            | WRITE_CLASS_OF_DEVICE
            | WRITE_SYNCHRONOUS_FLOW_CONTROL_ENABLE
            | SET_CONTROLLER_TO_HOST_FLOW_CONTROL
            | HOST_BUFFER_SIZE
            | WRITE_INQUIRY_MODE
            | WRITE_SIMPLE_PAIRING_MODE
            | WRITE_ERRONEOUS_DATA_REPORTING
            | SET_EVENT_MASK_PAGE_2
            | WRITE_LE_HOST_SUPPORT
            | WRITE_SECURE_CONNECTIONS_HOST_SUPPORT
            | LE_SET_EVENT_MASK
            | LE_SET_RANDOM_ADDRESS
            | LE_CREATE_CONNECTION_CANCEL
            | LE_CLEAR_FILTER_ACCEPT_LIST
            | LE_ADD_FILTER_ACCEPT_LIST
            | LE_REMOVE_FILTER_ACCEPT_LIST
            | LE_SET_HOST_CHANNEL_CLASSIFICATION
            | VENDOR_FC82
            | ESP_SET_ADV_REPORT_FLOW_CONTROL
            | ESP_UPDATE_ADV_REPORT_FLOW_CONTROL
            | ESP_CLEAR_LEGACY_ADVERTISING
            | ESP_ENABLE_CSA2
            | ESP_SET_LE_EVENT_MASK
            | VENDOR_FD82 => self.complete(op, &[0]),
            _ => {
                self.emit(LinkEvent::Unsupported(op));
                self.complete(op, &[1]);
            }
        }
    }
    fn acl(&mut self, packet: &[u8]) {
        let header = word(&packet[1..]);
        if packet.len() != 5 + word(&packet[3..]) as usize || header & 0xfff != HANDLE || !self.connected {
            self.emit(LinkEvent::Invalid(LinkError::AclLength));
            return;
        }
        let boundary = (header >> 12) & 3;
        if boundary == 0 || boundary == 2 {
            self.fragments.clear();
        } else if boundary != 1 || self.fragments.is_empty() {
            self.emit(LinkEvent::Invalid(LinkError::AclContinuation));
            return;
        }
        self.fragments.extend_from_slice(&packet[5..]);
        self.event(0x13, &[1, HANDLE as u8, 0, 1, 0]);
        if self.fragments.len() < 4 { return; }
        let len = word(&self.fragments) as usize;
        if len > 517 || self.fragments.len() > len + 4 {
            self.fragments.clear();
            self.emit(LinkEvent::Invalid(LinkError::L2capLength));
            return;
        }
        if self.fragments.len() < len + 4 { return; }
        let data = std::mem::take(&mut self.fragments);
        self.emit(LinkEvent::Data(word(&data[2..]), data[4..].to_vec()));
    }
}
impl HciController for Controller {
    fn send_h4(&mut self, packet: &[u8]) { self.send(packet); }
    fn poll_h4(&mut self) -> Option<Vec<u8>> { self.pop_packet() }
    fn reset(&mut self) {
        *self.link.borrow_mut() = LinkQueues::default();
        *self = Self::new(self.link.clone());
    }
    fn advance_to(&mut self, cycles: u64) {
        self.cycles = cycles;
        loop {
            let action = self.link.borrow_mut().to_controller.pop_front();
            let Some(action) = action else { break };
            match action {
                // a central the world placed out of reach does not get its CONNECT_IND through
                LinkAction::Connect if self.central_rssi.is_some_and(|r| r < SENSITIVITY_DBM) => {
                    self.link.borrow_mut().to_controller.push_front(LinkAction::Connect);
                    break;
                }
                LinkAction::Connect if self.advertising && !self.connected => self.connect(false),
                LinkAction::Advertisement(data, active) => {
                    let extended = self.scan.as_ref().is_some_and(|s| s.extended);
                    let p = report(extended, 0, 0, &PEER, &data, -35);
                    self.packets.push_back(p);
                    if active { let p = report(extended, 4, 0, &PEER, &data, -35); self.packets.push_back(p); }
                }
                LinkAction::Data(cid, pdu) if self.connected => self.l2cap(cid, &pdu),
                _ => {}
            }
        }
    }
    fn next_deadline(&self) -> Option<u64> { (!self.link.borrow().to_controller.is_empty()).then_some(self.cycles) }
    fn air_step(&mut self, air: &mut dyn world::ble::BleAir, now_us: u64) {
        if self.advertising {
            // what the world hears of the device: its ADV_IND with the address and data the host set
            let data = &self.adv[..self.adv.len().min(31)];
            let mut pdu = vec![self.adv_pdu_type, 6 + data.len() as u8];
            pdu.extend_from_slice(&ADDRESS);
            pdu.extend_from_slice(data);
            if self.aired.as_ref() != Some(&pdu) { air.ble_device_tx(37, &pdu, now_us); self.aired = Some(pdu); }
        } else { self.aired = None; }
        self.central_rssi = air.ble_central_rssi(now_us).map(|r| r.round().clamp(-127.0, 20.0) as i8);
        if self.connected {
            match self.central_rssi {
                Some(r) if r < SENSITIVITY_DBM => {
                    let since = *self.lost_since_us.get_or_insert(now_us);
                    if now_us - since >= SUPERVISION_US {
                        // Disconnection Complete, reason 0x08: connection timeout
                        self.event(5, &[0, HANDLE as u8, 0, 0x08]);
                        self.connected = false;
                        self.fragments.clear();
                        self.lost_since_us = None;
                        self.emit(LinkEvent::Disconnected);
                    }
                }
                _ => self.lost_since_us = None,
            }
        }
        let (interval, window) = self.scan_params;
        let active = self.active_scan;
        let Some(scan) = &mut self.scan else { return };
        if scan.cursor_us == u64::MAX { scan.cursor_us = now_us; scan.start_us = now_us; }
        let mut reports = Vec::new();
        while scan.cursor_us < now_us {
            let n = (scan.cursor_us - scan.start_us) / interval.max(1);
            let (ws, we) = (scan.start_us + n * interval, scan.start_us + n * interval + window.min(interval));
            let channel = 37 + (n % 3) as u8;
            if scan.cursor_us <= ws { air.ble_radio(ws, we, true); }
            let to = we.min(now_us);
            if scan.cursor_us < to {
                for h in air.ble_heard(channel, scan.cursor_us.max(ws), to) {
                    // the coexistence arbiter may have had the radio on WiFi meanwhile
                    if !air.ble_granted(h.start_us, h.start_us + world::ble::airtime_us(h.pdu.len())) { continue; }
                    let scannable = active && matches!(h.pdu[0] & 15, world::ble::ADV_IND | world::ble::ADV_SCAN_IND);
                    let end = h.start_us + world::ble::airtime_us(h.pdu.len());
                    let rsp = if scannable { air.ble_scan_request(h.peer, channel, end + world::ble::T_IFS_US + world::ble::airtime_us(14)) } else { None };
                    reports.push(h);
                    reports.extend(rsp);
                }
            }
            scan.cursor_us = if now_us < we { now_us } else { ws + interval.max(1) };
        }
        for h in reports {
            let addr: [u8; 6] = h.pdu[2..8].try_into().unwrap();
            let kind = match h.pdu[0] & 15 { 0 => 0, 1 => 1, 6 => 2, 2 => 3, 4 => 4, _ => continue };
            if scan.filter_duplicates && !scan.seen.insert((addr, kind)) { continue; }
            self.packets.push_back(report(scan.extended, kind, (h.pdu[0] >> 6) & 1, &addr, &h.pdu[8..], h.rssi_dbm));
        }
    }
}
