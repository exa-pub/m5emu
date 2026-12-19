//! Property tests over everything a firmware (or the network) can send into the world: 802.11
//! frames into the access point and the network behind it (DHCP, DNS, ARP, ICMP, TCP to the
//! virtual servers), BLE link-layer and ATT PDUs, BR/EDR baseband packets with LMP and L2CAP
//! (signalling, SDP, RFCOMM, AVDTP). The property is the robustness rule of the project: input
//! from the guest never panics or hangs the world, whatever it is.
//!
//! Inputs are half random bytes, half frames built from the protocols' own headers with random
//! fields, so that parsing gets past the first length check. `PROPTEST_CASES=100000 cargo test
//! --release -p world --test fuzz` runs a long campaign; the default (256 cases a property)
//! keeps it in the ordinary test run.
use proptest::prelude::*;
use world::air::{Air, RxView, TxVector};
use world::wifi::Station;
use world::wifi::ApConfig;

const BSSID: [u8; 6] = [0x02, 0x53, 0x49, 0x4d, 0x00, 0x01];
const STA: [u8; 6] = [0x24, 0x0a, 0xc4, 0x12, 0x34, 0x56];

/// A byte vector: random, or `base` with random bytes changed, cut or appended.
fn mutated(base: Vec<u8>) -> impl Strategy<Value = Vec<u8>> {
    let len = base.len();
    prop_oneof![
        prop::collection::vec(any::<u8>(), 0..300),
        (prop::collection::vec((0..len.max(1), any::<u8>()), 0..6), 0..=len, prop::collection::vec(any::<u8>(), 0..64)).prop_map(move |(edits, cut, tail)| {
            let mut v = base.clone();
            for (i, b) in edits { if i < v.len() { v[i] = b; } }
            v.truncate(cut.max(v.len().min(cut)));
            v.extend(tail);
            v
        }),
    ]
}

/// An IPv4 packet with a random protocol and ports the network behind the access point serves.
fn ipv4() -> impl Strategy<Value = Vec<u8>> {
    (prop::sample::select(vec![1u8, 6, 17, 2]), prop::sample::select(vec![53u16, 67, 68, 80, 123, 7, 443, 1883, 9999]),
     any::<u16>(), prop::sample::select(vec![[10u8, 0, 2, 2], [10, 0, 2, 3], [10, 0, 2, 100], [10, 0, 2, 101], [10, 0, 2, 102], [10, 0, 2, 103], [255, 255, 255, 255], [8, 8, 8, 8]]),
     any::<u8>(), prop::collection::vec(any::<u8>(), 0..200), any::<bool>())
        .prop_map(|(proto, dport, sport, dst, flags, body, fix_len)| {
            let mut l4 = Vec::new();
            l4.extend_from_slice(&sport.to_be_bytes());
            l4.extend_from_slice(&dport.to_be_bytes());
            match proto {
                17 => { l4.extend_from_slice(&((8 + body.len()) as u16).to_be_bytes()); l4.extend_from_slice(&[0, 0]); }
                6 => { l4.extend_from_slice(&[0, 0, 0, 1, 0, 0, 0, 0, 0x50, flags, 0xff, 0xff, 0, 0, 0, 0]); }
                _ => {}
            }
            l4.extend(body);
            let total = if fix_len { 20 + l4.len() } else { l4.len() / 2 };
            let mut ip = vec![0x45, 0, (total >> 8) as u8, total as u8, 0, 1, 0x40, 0, 64, proto, 0, 0, 10, 0, 2, 15];
            ip.extend_from_slice(&dst);
            ip.extend(l4);
            ip
        })
}

/// An Ethernet frame from the station: ARP, IPv4 or anything.
fn ethernet() -> impl Strategy<Value = Vec<u8>> {
    (prop_oneof![
        ipv4().prop_map(|ip| (0x0800u16, ip)),
        prop::collection::vec(any::<u8>(), 0..60).prop_map(|b| (0x0806u16, b)),
        (any::<u16>(), prop::collection::vec(any::<u8>(), 0..60)),
    ]).prop_flat_map(|(et, body)| {
        let mut f = vec![0x02, 0x53, 0x49, 0x4d, 0x00, 0x02];
        f.extend_from_slice(&STA);
        f.extend_from_slice(&et.to_be_bytes());
        f.extend(body);
        mutated(f)
    })
}

/// An 802.11 frame from the station: management, control or data (with LLC/SNAP and EAPOL,
/// IPv4 or ARP), its fields random.
fn dot11() -> impl Strategy<Value = Vec<u8>> {
    let fc = prop::sample::select(vec![0x00u8, 0x10, 0x20, 0x40, 0x80, 0xa0, 0xb0, 0xc0, 0xd0, 0xe0, 0x84, 0x94, 0xa4, 0xb4, 0xc4, 0xd4, 0x08, 0x48, 0x88, 0xc8]);
    let body = prop_oneof![
        prop::collection::vec(any::<u8>(), 0..200),
        (prop::sample::select(vec![0x888eu16, 0x0800, 0x0806, 0x86dd]), prop::collection::vec(any::<u8>(), 0..200), ipv4())
            .prop_map(|(et, rand, ip)| {
                let mut b = vec![0xaa, 0xaa, 3, 0, 0, 0];
                b.extend_from_slice(&et.to_be_bytes());
                if et == 0x0800 { b.extend(ip) } else { b.extend(rand) }
                b
            }),
    ];
    (fc, any::<u8>(), any::<bool>(), body).prop_flat_map(|(fc, flags, qos, body)| {
        let mut f = vec![fc, flags | 0x01, 0, 0];
        f.extend_from_slice(&BSSID);
        f.extend_from_slice(&STA);
        f.extend_from_slice(&BSSID);
        f.extend_from_slice(&[0x10, 0]);
        if qos && fc & 0x8c == 0x88 { f.extend_from_slice(&[0, 0]); }
        f.extend(body);
        mutated(f)
    })
}

#[derive(Clone, Debug)]
enum AirOp { Tx(Vec<u8>), Rx(u32), Wait(u64) }

fn air_ops() -> impl Strategy<Value = Vec<AirOp>> {
    prop::collection::vec(prop_oneof![
        4 => dot11().prop_map(AirOp::Tx),
        1 => (0u32..8).prop_map(AirOp::Rx),
        1 => (0u64..200_000).prop_map(AirOp::Wait),
    ], 1..40)
}

fn run_air(psk: bool, ops: &[AirOp]) {
    let mut s = Station::default();
    let cfg = ApConfig::parse(if psk { "ssid=fuzz,psk=password1" } else { "ssid=fuzz" }).unwrap();
    s.attach_new(cfg, None, false, false, false);
    let mut now = 1_000u64;
    if !psk {
        // authenticated and associated first (open system), so that data frames reach the
        // network behind the access point
        let mgmt = |fc: u8, body: &[u8]| { let mut f = vec![fc, 0, 0, 0]; f.extend_from_slice(&BSSID); f.extend_from_slice(&STA); f.extend_from_slice(&BSSID); f.extend_from_slice(&[0, 0]); f.extend_from_slice(body); f };
        let mut assoc = vec![0x21, 0x04, 0x0a, 0, 0, 4];
        assoc.extend_from_slice(b"fuzz");
        assoc.extend_from_slice(&[1, 8, 0x82, 0x84, 0x8b, 0x96, 0x0c, 0x12, 0x18, 0x24]);
        for f in [mgmt(0xb0, &[0, 0, 1, 0, 0, 0]), mgmt(0x00, &assoc)] {
            let o = s.station_tx(&f, TxVector { phy: None }, now);
            now = now.max(o.done_at_us) + 1_000;
            s.advance_to(now);
        }
    }
    for op in ops {
        match op {
            AirOp::Tx(f) => { let o = s.station_tx(f, TxVector { phy: None }, now); now = now.max(o.done_at_us); }
            AirOp::Rx(free) => {
                let view = RxView { free_descriptors: *free, free_bytes: *free * 1600, paced: *free % 2 == 0 };
                if let Some(p) = s.rx_due(now, &view) { s.rx_result(p.id, u64::MAX, now); }
            }
            AirOp::Wait(dt) => { now += dt; s.advance_to(now); }
        }
    }
    now += 1_000_000;
    s.advance_to(now);
}

proptest! {
    #[test]
    fn the_access_point_and_its_network_take_any_frame_from_the_station(psk in any::<bool>(), ops in air_ops()) {
        run_air(psk, &ops);
    }

    #[test]
    fn the_network_takes_any_ethernet_frame(frames in prop::collection::vec(ethernet(), 1..30)) {
        let mut n = world::net::VirtualNet::new(false);
        let mut now = 0;
        for f in &frames { now += 1_000; n.handle(f, now); n.poll(now); }
        n.poll(now + 10_000_000);
    }

    #[test]
    fn rsne_and_rate_parsers_take_anything(d in prop::collection::vec(any::<u8>(), 0..64), s in "\\PC{0,8}") {
        let _ = world::wifi::parse_rsne(&d);
        let _ = world::wifi::parse_rate(&s);
        let _ = ApConfig::parse(&s);
    }
}

// ------------------------------------------------------------------ BLE

mod ble {
    use super::*;
    use world::ble::link::{ConnParams, GattServer, Link, Role};

    fn params() -> ConnParams {
        ConnParams { access_address: 0x7176_4129, crc_init: 0x55_5555, win_size: 2, win_offset: 0, interval: 24, latency: 0, timeout: 100,
                     channel_map: [0xff, 0xff, 0xff, 0xff, 0x1f], hop: 7, sca: 5, csa2: false, phy: 1, aux: false }
    }

    /// A data channel PDU: header with a random LLID, NESN, SN, MD; a control PDU with a random
    /// opcode and fields; or random bytes.
    fn data_pdu() -> impl Strategy<Value = Vec<u8>> {
        prop_oneof![
            prop::collection::vec(any::<u8>(), 0..40),
            (0u8..0x20, prop::collection::vec(any::<u8>(), 0..26), any::<u8>()).prop_map(|(op, rest, hdr)| {
                let mut p = vec![hdr & 0x1c | 3, (1 + rest.len()) as u8, op];
                p.extend(rest);
                p
            }),
            (prop::collection::vec(any::<u8>(), 0..27), any::<u8>(), any::<u16>(), prop::sample::select(vec![4u16, 5, 6, 0x40])).prop_map(|(att, hdr, len, cid)| {
                let mut payload = len.to_le_bytes().to_vec();
                payload.extend_from_slice(&cid.to_le_bytes());
                payload.extend(att);
                payload.truncate(27);
                let mut p = vec![hdr & 0x1c | if hdr & 1 != 0 { 1 } else { 2 }, payload.len() as u8];
                p.extend(payload);
                p
            }),
        ]
    }

    proptest! {
        /// The device as central talking to a world peripheral, and as peripheral to the world's
        /// central, with PDUs that may be anything, at times that may be anything.
        #[test]
        fn links_take_any_pdu(central in any::<bool>(), steps in prop::collection::vec((data_pdu(), 0u64..60_000, 0u8..40), 1..60)) {
            let role = if central { Role::Central } else { Role::Peripheral };
            let mut l = Link::new(role, params(), 0);
            let server = GattServer::new("fuzz", Some((0x180d, 0x2a38, vec![1])));
            let mut t = 0u64;
            for (pdu, dt, ch) in steps {
                t += dt;
                match role {
                    Role::Peripheral => {
                        l.peripheral_rx(ch, &pdu, t);
                        let _ = l.peripheral_tx(ch, t, t + 2_000);
                        l.peripheral_advance(t);
                    }
                    Role::Central => {
                        if let Some((s, ch, _)) = l.central_tx(t, t + 60_000) { t = s; l.central_rx(ch, &pdu, s + 300); }
                        l.central_advance(t);
                    }
                }
                while let Some(e) = l.events.pop_front() {
                    if let world::ble::link::HostEvent::L2cap(4, req) = e { if let Some(a) = server.request(&req) { l.send_l2cap(4, &a); } }
                }
            }
        }

        /// Any CONNECT_IND a device sends, its parameters taken as they come.
        #[test]
        fn any_connect_ind_makes_a_link_that_runs(mut pdu in prop::collection::vec(any::<u8>(), 36..=36), events in 1u32..200) {
            pdu[0] = pdu[0] & 0xf0 | 5;
            pdu[1] = 34;
            let (_, _, p) = ConnParams::parse(&pdu).unwrap();
            let mut l = Link::new(Role::Peripheral, p, 0);
            let mut t = 0;
            for _ in 0..events { t += 10_000; l.peripheral_advance(t); }
        }

        #[test]
        fn the_gatt_server_answers_any_request(p in prop::collection::vec(any::<u8>(), 0..30)) {
            let _ = GattServer::new("fuzz", Some((0x180d, 0x2a38, vec![1]))).request(&p);
        }

        /// The world's BLE side as the device's radio feeds it: advertising PDUs (a
        /// CONNECT_IND among them) and data channel PDUs on any channel.
        #[test]
        fn the_ble_world_takes_any_radio_pdu(steps in prop::collection::vec((prop::collection::vec(any::<u8>(), 0..60), 0u8..40, 0u64..50_000, any::<bool>()), 1..40)) {
            let mut b = world::ble::Ble::default();
            let mut m = world::radio::Medium::new(1.0, world::SplitMix64::new(1));
            b.command(&["thermo", "sensor", "at", "1,0"], &m, 0).unwrap();
            b.command(&["central", "at", "3,0"], &m, 0).unwrap();
            b.host_connect();
            let mut t = 0;
            for (mut pdu, ch, dt, adv) in steps {
                t += dt;
                if adv {
                    if pdu.len() >= 2 && pdu[0] & 15 == 5 { pdu.resize(36, 0); pdu[1] = 34; }
                    b.device_tx(Some(&mut m), ch % 3 + 37, &pdu, t);
                    let _ = b.adv_response(&mut m, ch % 3 + 37, &pdu, t + 100);
                } else {
                    b.conn_tx(&mut m, ch % 37, &pdu, t);
                    let _ = b.conn_rx(&mut m, ch % 37, t, t + 10_000);
                }
                let _ = b.host_poll(t);
            }
        }
    }
}

// ------------------------------------------------------------------ BR/EDR

mod bredr {
    use super::*;
    use world::bt::{host::Host, link::Link, Fhs, Packet, DM1, LLID_CONT, LLID_LMP, LLID_START};

    const DEVICE: [u8; 6] = [3, 0x35, 0x4d, 0xc4, 0x0a, 0x24];
    const PHONE: [u8; 6] = [0x13, 0x71, 0xda, 0x7d, 0x1a, 0];

    /// An L2CAP frame: to the signalling channel with a random code, to a channel the phone
    /// opens (0x40..), or random bytes; its length field right or not.
    fn l2cap() -> impl Strategy<Value = Vec<u8>> {
        prop_oneof![
            prop::collection::vec(any::<u8>(), 0..80),
            (prop::sample::select(vec![1u16, 0x40, 0x41, 0x42, 0x43, 0x44]), 0u8..0x20, any::<u8>(), prop::collection::vec(any::<u8>(), 0..60), any::<bool>())
                .prop_map(|(cid, code, id, data, right)| {
                    let mut p = if cid == 1 { let mut s = vec![code, id]; s.extend_from_slice(&(data.len() as u16).to_le_bytes()); s } else { Vec::new() };
                    p.extend(data);
                    let len = if right { p.len() as u16 } else { (p.len() as u16).wrapping_mul(3) };
                    let mut f = len.to_le_bytes().to_vec();
                    f.extend_from_slice(&cid.to_le_bytes());
                    f.extend(p);
                    f
                }),
        ]
    }

    proptest! {
        /// The phone's link manager and L2CAP reassembly with any packet from the device.
        #[test]
        fn the_phones_link_takes_any_packet(steps in prop::collection::vec((prop::sample::select(vec![LLID_LMP, LLID_START, LLID_CONT, 0]), prop::collection::vec(any::<u8>(), 0..30), any::<bool>(), any::<bool>()), 1..60)) {
            let mut l = Link::new(DEVICE, PHONE, 1, 0, b"1234".to_vec(), None, false);
            let mut t = 0;
            for (llid, payload, seqn, arqn) in steps {
                let _ = l.master_tx(t);
                l.slave_rx(&Packet { lt_addr: 1, ptype: DM1, flow: true, arqn, seqn, llid, pflow: true, payload }, t + 625);
                t += 1_250;
            }
        }

        /// The phone's host (signalling, SDP, RFCOMM, AVDTP, AVRCP) with any L2CAP frame, while
        /// it opens SPP and A2DP.
        #[test]
        fn the_phones_host_takes_any_l2cap_frame(frames in prop::collection::vec(l2cap(), 1..40), cmds in prop::collection::vec(0usize..5, 0..4)) {
            let mut h = Host::new(false);
            let _ = h.start();
            for c in cmds { let _ = h.command(["spp", "a2dp", "send hello", "play tone 440 1", "stop"][c], 0); }
            let mut t = 0;
            for f in &frames { t += 1_000; let _ = h.l2cap_rx(f); let _ = h.step(t, 0); }
        }

        #[test]
        fn fhs_unpacks_anything(b in prop::collection::vec(any::<u8>(), 0..24)) { let _ = Fhs::unpack(&b); }
    }
}
