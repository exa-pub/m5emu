use super::*;

fn config() -> ApConfig { config_for_tests() }

fn station_frame(fc: u16, payload: &[u8]) -> Vec<u8> {
    let mut frame = vec![0; 24];
    frame[..2].copy_from_slice(&fc.to_le_bytes());
    frame[4..10].copy_from_slice(&config().bssid);
    frame[10..16].copy_from_slice(&[2, 3, 4, 5, 6, 7]);
    frame.extend_from_slice(payload);
    frame
}

#[test]
fn auth_rejects_every_truncated_fixed_body() {
    let valid = station_frame(11 << 4, &[0, 0, 1, 0, 0, 0]);
    for len in 0..valid.len() {
        let mut ap = VirtualAp::new(config(), true);
        assert!(ap.on_station_tx(&valid[..len], 0).is_none());
        assert_eq!(ap.state, StaState::Idle, "length {len}");
        assert!(ap.queue.is_empty(), "length {len}");
    }
    let mut ap = VirtualAp::new(config(), false);
    assert!(ap.on_station_tx(&valid, 0).is_none());
    assert_eq!(ap.state, StaState::Authenticated);
    assert_eq!(ap.queue.len(), 1);
}

fn eapol_message4() -> Vec<u8> {
    let mut body = vec![0; 99];
    body[0] = 2;
    body[1] = 3;
    body[2..4].copy_from_slice(&95u16.to_be_bytes());
    body[4] = 2;
    body[5..7].copy_from_slice(&0x0300u16.to_be_bytes());
    body
}

/// `body` with its MIC under `kck` (key descriptor version 2).
fn signed(mut body: Vec<u8>, kck: &[u8]) -> Vec<u8> {
    body[81..97].fill(0);
    let mic = esp_periph::crypto::hmac_sha1(kck, &body);
    body[81..97].copy_from_slice(&mic[..16]);
    body
}

fn send_eapol(ap: &mut VirtualAp, body: &[u8]) {
    ap.state = StaState::Associated;
    let mut payload = vec![0xaa, 0xaa, 3, 0, 0, 0, 0x88, 0x8e];
    payload.extend_from_slice(body);
    assert!(ap.on_station_tx(&station_frame(0x0108, &payload), 0).is_none());
}

#[test]
fn eapol_rejects_declared_lengths_shorter_than_key_header() {
    for len in 0..95u16 {
        let mut body = eapol_message4();
        body[2..4].copy_from_slice(&len.to_be_bytes());
        // Exercise the message-2 slices as well as the message-4 state transition.
        for (state, key_info) in [(WpaState::AwaitingMessage2, 0x0100u16), (WpaState::AwaitingMessage4, 0x0300)] {
            body[5..7].copy_from_slice(&key_info.to_be_bytes());
            let mut ap = VirtualAp::new(config(), false);
            ap.wpa.state = state;
            send_eapol(&mut ap, &body);
            assert_eq!(ap.wpa.state, state, "declared length {len}");
            assert!(ap.queue.is_empty());
        }
    }
}

#[test]
fn eapol_rejects_truncated_declared_payload_and_key_data() {
    for (declared, key_data) in [(96u16, 0u16), (95, 1), (u16::MAX, 0)] {
        let mut body = eapol_message4();
        body[2..4].copy_from_slice(&declared.to_be_bytes());
        body[97..99].copy_from_slice(&key_data.to_be_bytes());
        let mut ap = VirtualAp::new(config(), false);
        ap.wpa.state = WpaState::AwaitingMessage4;
        send_eapol(&mut ap, &body);
        assert_eq!(ap.wpa.state, WpaState::AwaitingMessage4);
        assert!(ap.queue.is_empty());
    }
}

#[test]
fn eapol_allows_bytes_after_declared_payload() {
    let mut body = signed(eapol_message4(), &[7; 16]);
    body.extend_from_slice(&[0xff; 8]);
    let mut ap = VirtualAp::new(config(), false);
    ap.wpa.state = WpaState::AwaitingMessage4;
    ap.wpa.kck_kek = Some([7; 32]);
    send_eapol(&mut ap, &body);
    assert_eq!(ap.wpa.state, WpaState::Installed);
}

/// Message 2 with the SNonce `nonce`, its MIC made with the access point's own PMK (the station
/// knows the passphrase).
fn signed_message2(ap: &VirtualAp, nonce: u8) -> Vec<u8> {
    let mut m2 = eapol_message4();
    m2[5..7].copy_from_slice(&0x010au16.to_be_bytes());
    m2[17..49].fill(nonce);
    let (aa, spa) = (ap.cfg.bssid, [2u8, 3, 4, 5, 6, 7]);
    let (lo_mac, hi_mac) = if aa <= spa { (aa, spa) } else { (spa, aa) };
    let sn = [nonce; 32];
    let (lo_n, hi_n) = if ap.wpa.anonce <= sn { (ap.wpa.anonce, sn) } else { (sn, ap.wpa.anonce) };
    let data = [&lo_mac[..], &hi_mac[..], &lo_n[..], &hi_n[..]].concat();
    let ptk = esp_periph::crypto::prf(&ap.wpa.pmk, "Pairwise key expansion", &data, 384);
    m2[81..97].fill(0);
    let n = 4 + u16::from_be_bytes([m2[2], m2[3]]) as usize;
    let mic = esp_periph::crypto::hmac_sha1(&ptk[..16], &m2[..n]);
    m2[81..97].copy_from_slice(&mic[..16]);
    m2
}

#[test]
fn a_wrong_passphrase_gets_message_1_four_times_then_a_deauthentication() {
    let mut cfg = config();
    cfg.psk = Some("esp32sim-pass".into());
    let mut ap = VirtualAp::new(cfg, false);
    ap.next_beacon_us = u64::MAX;
    ap.on_station_tx(&station_frame(11 << 4, &[0, 0, 1, 0, 0, 0]), 0);
    ap.on_station_tx(&station_frame(0, &[1, 0, 0, 0]), 0);
    let mut m2 = eapol_message4();
    m2[5..7].copy_from_slice(&0x010au16.to_be_bytes());
    m2[81..97].fill(0x11);                                       // a MIC from another passphrase
    send_eapol(&mut ap, &m2);
    assert_eq!((ap.wpa.state, ap.mic_failures), (WpaState::AwaitingMessage2, 1), "dropped");
    let mut sent = Vec::new();
    for t in (0..6_000_000).step_by(1_000) {
        for f in ap.step(t) { if f.frame.len() > 32 && f.frame[32..].get(5..7) == Some(&0x008au16.to_be_bytes()[..]) || f.frame[0] == 0xc0 { sent.push((t, f.frame[0], f.frame.len())); } }
    }
    let m1: Vec<u64> = sent.iter().filter(|s| s.1 == 0x08).map(|s| s.0).collect();
    assert_eq!(m1, [30_000, 130_000, 1_130_000, 2_130_000], "message 1 at 30 ms, then after 100 ms and twice after 1 s");
    let deauth = sent.iter().find(|s| s.1 == 0xc0).expect("a deauthentication");
    assert_eq!(deauth.0, 3_130_000);
    assert_eq!(ap.state, StaState::Idle);
}

#[test]
fn wpa_handshake_installs_keys_only_after_message4() {
    let mut cfg = config();
    cfg.psk = Some("esp32sim-pass".into());
    let mut ap = VirtualAp::new(cfg, false);
    assert_eq!(ap.wpa.state, WpaState::Idle);
    ap.on_station_tx(&station_frame(11 << 4, &[0, 0, 1, 0, 0, 0]), 0);
    ap.on_station_tx(&station_frame(0, &[1, 0, 0, 0]), 0);
    assert_eq!(ap.wpa.state, WpaState::AwaitingMessage2);
    let m1 = &ap.queue.last().unwrap().frame[32..];
    assert_eq!(&m1[5..7], &0x008au16.to_be_bytes());
    assert_eq!(&m1[81..97], &[0; 16]);
    ap.queue.clear();

    let m2 = signed_message2(&ap, 0x5a);
    send_eapol(&mut ap, &m2);
    assert_eq!(ap.wpa.state, WpaState::AwaitingMessage4);
    let m3 = &ap.queue.last().unwrap().frame[32..];
    assert_eq!(&m3[5..7], &0x13cau16.to_be_bytes());
    assert_ne!(&m3[81..97], &[0; 16]);
    let ethernet = [0u8; 14];
    assert_eq!(ap.data_from_ds(&ethernet).unwrap()[1] & 0x40, 0);

    send_eapol(&mut ap, &eapol_message4());
    assert_eq!((ap.wpa.state, ap.mic_failures), (WpaState::AwaitingMessage4, 1), "a message 4 without the right MIC");
    let kck = ap.wpa.kck_kek.unwrap();
    send_eapol(&mut ap, &signed(eapol_message4(), &kck[..16]));
    assert_eq!(ap.wpa.state, WpaState::Installed);
    let protected = ap.data_from_ds(&ethernet).unwrap();
    assert_eq!(protected[1] & 0x40, 0x40);
    assert_eq!(protected.len(), 24 + 8 + 8 + 8); // MAC, CCMP, LLC/SNAP and MIC
}

#[test]
fn data_to_eth_rejects_every_truncated_header() {
    let mut payload = vec![0xaa, 0xaa, 3, 0, 0, 0, 0x08, 0];
    payload.extend_from_slice(&[1, 2, 3]);
    for fc in [0x0108, 0x0188] {
        let mut frame = station_frame(fc, &[]);
        if fc == 0x0188 { frame.extend_from_slice(&[0; 2]); }
        let header_len = frame.len() + 8;
        frame.extend_from_slice(&payload);
        for len in 0..header_len {
            assert!(data_to_eth(&frame[..len]).is_none(), "length {len}");
        }
        assert_eq!(data_to_eth(&frame).unwrap()[12..], [0x08, 0, 1, 2, 3]);
    }
}

#[test]
fn ap_configuration_keeps_defaults_and_recognizes_aliases() {
    let cfg = ApConfig::parse("").unwrap();
    assert_eq!(cfg.ssid, "esp32sim");
    assert_eq!(cfg.bssid, [2, 0x53, 0x49, 0x4d, 0, 1]);
    assert_eq!(cfg.channel, 6);
    assert!(cfg.psk.is_none());
    for channel in ["chan", "channel", "ch"] {
        for psk in ["psk", "password", "pass"] {
            let spec = format!("ssid=test,{channel}=11,{psk}=s=ecret,bssid=02:ab:CD:00:12:ff");
            let cfg = ApConfig::parse(&spec).unwrap();
            assert_eq!(cfg.ssid, "test");
            assert_eq!(cfg.channel, 11);
            assert_eq!(cfg.psk.as_deref(), Some("s=ecret"));
            assert_eq!(cfg.bssid, [2, 0xab, 0xcd, 0, 0x12, 0xff]);
        }
    }
}

#[test]
fn ap_configuration_rejects_unknown_options_and_invalid_values() {
    for spec in [
        "passwd=secret", "pass", "ssid=x,", "=x", "channel=0", "channel=15",
        "channel=256", "channel=-1", "channel=no", "bssid=02:53:49:4d:00",
        "bssid=02:53:49:4d:00:01:02", "bssid=02:xx:53:49:4d:00:01",
        "bssid=02:53:49:4d:00:GG", "bssid=2:53:49:4d:00:01", "bssid=+2:53:49:4d:00:01",
    ] {
        assert!(ApConfig::parse(spec).is_err(), "accepted {spec}");
    }
}

/// 802.11r with FT-PSK, as a station sees it: the initial mobility domain association with AP1
/// (FTE with the key holders, key descriptor version 3 with a CMAC MIC), then FT authentication
/// and reassociation at AP2 of the same SSID, whose MICs verify both ways and which installs the
/// keys without a four-way handshake. The station's side is computed here with the same
/// definitions; ESP-IDF's supplicant (examples/wifi/roaming) is the independent check.
#[test]
fn ft_psk_initial_association_then_a_fast_transition_to_another_access_point() {
    let sta = [2u8, 3, 4, 5, 6, 7];
    let mut cfg = config();
    cfg.psk = Some("esp32sim-pass".into());
    cfg.profile = super::profile::ENTERPRISE;
    let mut ap1 = VirtualAp::new(cfg.clone(), false);
    ap1.next_beacon_us = u64::MAX;
    let mut cfg2 = cfg.clone(); cfg2.bssid = [0x02, 0x53, 0x49, 0x4d, 0, 2];
    let mut ap2 = VirtualAp::new(cfg2, false);
    ap2.name = "AP2".into(); ap2.next_beacon_us = u64::MAX;
    let rsne_ft = |pmkid: Option<&[u8; 16]>| {
        let mut b = vec![1, 0, 0, 0x0f, 0xac, 4, 1, 0, 0, 0x0f, 0xac, 4, 1, 0, 0, 0x0f, 0xac, 4, 0, 0];
        if let Some(p) = pmkid { b.extend_from_slice(&[1, 0]); b.extend_from_slice(p); }
        let mut e = vec![48, b.len() as u8]; e.extend(b); e
    };
    let mde = vec![54, 3, MOBILITY_DOMAIN[0], MOBILITY_DOMAIN[1], 0];

    // open authentication and association choosing FT-PSK
    ap1.on_station_tx(&station_frame(11 << 4, &[0, 0, 1, 0, 0, 0]), 0);
    let mut req = vec![0x31, 0, 10, 0];
    req.extend_from_slice(&rsne_ft(None)); req.extend_from_slice(&mde);
    ap1.queue.clear();
    ap1.on_station_tx(&station_frame(0, &req), 0);
    let resp = ap1.queue.iter().find(|f| f.frame[0] == 0x10).unwrap().frame.clone();
    let r = ies(&resp, 30);
    assert!(r.iter().any(|(id, d)| *id == 54 && d[..2] == MOBILITY_DOMAIN), "MDE");
    let fte1 = r.iter().find(|(id, _)| *id == 55).map(|(_, d)| d.to_vec()).expect("FTE");
    let holders = ies(&fte1, 82);
    assert!(holders.iter().any(|(id, d)| *id == 1 && *d == cfg.bssid) && holders.iter().any(|(id, d)| *id == 3 && *d == b"ap1.m5emu"));
    let m1 = &ap1.queue.iter().find(|f| f.frame.len() > 32 && f.frame[30..32] == [0x88, 0x8e]).unwrap().frame[32..];
    assert_eq!(&m1[5..7], &0x008bu16.to_be_bytes(), "key descriptor version 3");

    // message 2 with a CMAC MIC over the FT PTK: message 3 follows, with PMKR1Name
    let k1 = ft_keys(&ap1.wpa.pmk, cfg.ssid.as_bytes(), b"ap1.m5emu", &cfg.bssid, &sta);
    let snonce = [0x5a; 32];
    let ptk = ft_ptk(&k1.pmk_r1, &snonce, &ap1.wpa.anonce, &cfg.bssid, &sta);
    let mut m2 = eapol_message4();
    m2[5..7].copy_from_slice(&0x010bu16.to_be_bytes()); m2[17..49].copy_from_slice(&snonce);
    let mic = esp_periph::crypto::aes128_cmac(&ptk[..16].try_into().unwrap(), &m2);
    m2[81..97].copy_from_slice(&mic);
    ap1.queue.clear();
    send_eapol(&mut ap1, &m2);
    assert_eq!(ap1.wpa.state, WpaState::AwaitingMessage4, "the CMAC verified");
    let m3 = &ap1.queue.last().unwrap().frame[32..];
    assert_eq!(&m3[5..7], &0x13cbu16.to_be_bytes());
    let mut m3z = m3.to_vec(); m3z[81..97].fill(0);
    assert_eq!(&m3[81..97], &esp_periph::crypto::aes128_cmac(&ptk[..16].try_into().unwrap(), &m3z)[..]);

    // FT authentication at AP2: PMKR0Name from AP1's R0KH, the SNonce
    let snonce2 = [0x77; 32];
    let mut fte_req = vec![0, 0]; fte_req.extend_from_slice(&[0; 16]); fte_req.extend_from_slice(&[0; 32]); fte_req.extend_from_slice(&snonce2);
    fte_req.extend_from_slice(&[3, 9]); fte_req.extend_from_slice(b"ap1.m5emu");
    let mut auth = vec![2, 0, 1, 0, 0, 0];
    auth.extend_from_slice(&rsne_ft(Some(&k1.pmk_r0_name))); auth.extend_from_slice(&mde);
    auth.push(55); auth.push(fte_req.len() as u8); auth.extend_from_slice(&fte_req);
    let mut f = station_frame(11 << 4, &auth); f[4..10].copy_from_slice(&ap2.cfg.bssid); f[16..22].copy_from_slice(&ap2.cfg.bssid);
    ap2.on_station_tx(&f, 0);
    let a = ap2.queue.last().unwrap().frame.clone();
    assert_eq!(&a[24..30], &[2, 0, 2, 0, 0, 0], "FT, sequence 2, success");
    let fte_a = ies(&a, 30).into_iter().find(|(id, _)| *id == 55).map(|(_, d)| d.to_vec()).unwrap();
    let mut anonce = [0u8; 32]; anonce.copy_from_slice(&fte_a[18..50]);
    let k2 = ft_keys(&ap1.wpa.pmk, cfg.ssid.as_bytes(), b"ap1.m5emu", &ap2.cfg.bssid, &sta);
    let ptk2 = ft_ptk(&k2.pmk_r1, &snonce2, &anonce, &ap2.cfg.bssid, &sta);

    // the reassociation with the MIC: AP2 answers with its own MIC and the group key
    let rsne_r1 = rsne_ft(Some(&k2.pmk_r1_name));
    let mut fte_r = super::fte(3, Some(&anonce), Some(&snonce2), &ap2.cfg.bssid, b"ap1.m5emu", &[]);
    let mic = ft_mic(&ptk2[..16], &sta, &ap2.cfg.bssid, 5, &rsne_r1, &mde, &fte_r);
    fte_r[4..20].copy_from_slice(&mic);
    let mut reassoc = vec![0x31, 0, 10, 0]; reassoc.extend_from_slice(&cfg.bssid);
    reassoc.extend_from_slice(&rsne_r1); reassoc.extend_from_slice(&mde); reassoc.extend_from_slice(&fte_r);
    let mut f = station_frame(2 << 4, &reassoc); f[4..10].copy_from_slice(&ap2.cfg.bssid); f[16..22].copy_from_slice(&ap2.cfg.bssid);
    ap2.queue.clear();
    ap2.on_station_tx(&f, 0);
    let rr = ap2.queue.iter().find(|f| f.frame[0] == 0x30).expect("a reassociation response").frame.clone();
    assert_eq!(&rr[26..28], &[0, 0], "success");
    let raw = |id: u8| { let mut p = 30; loop { if rr[p] == id { break rr[p..p + 2 + rr[p + 1] as usize].to_vec(); } p += 2 + rr[p + 1] as usize; } };
    let (rs, md, ft) = (raw(48), raw(54), raw(55));
    assert_eq!(ft[3], 3, "element count");
    assert_eq!(&ft[4..20], &ft_mic(&ptk2[..16], &sta, &ap2.cfg.bssid, 6, &rs, &md, &ft)[..], "the response MIC verifies");
    assert!(ies(&ft, 84).iter().any(|(id, d)| *id == 2 && d.len() == 11 + 24), "the wrapped GTK");
    assert_eq!((ap2.state, ap2.wpa.state), (StaState::Associated, WpaState::Installed), "no four-way handshake");

    // a wrong MIC is refused with status 55
    let mut ap3 = VirtualAp::new(ap2.cfg.clone(), false); ap3.name = "AP2".into(); ap3.next_beacon_us = u64::MAX;
    let mut f = station_frame(11 << 4, &auth); f[4..10].copy_from_slice(&ap3.cfg.bssid);
    ap3.on_station_tx(&f, 0);
    let mut bad = reassoc.clone(); let n = bad.len(); bad[n - 30] ^= 1;
    let mut f = station_frame(2 << 4, &bad); f[4..10].copy_from_slice(&ap3.cfg.bssid);
    ap3.queue.clear();
    ap3.on_station_tx(&f, 0);
    assert_eq!(&ap3.queue.last().unwrap().frame[26..28], &55u16.to_le_bytes());
}

#[test]
fn ap_configuration_takes_the_20_mhz_channels_of_5_ghz() {
    for (ch, ok) in [(36, true), (64, true), (100, true), (144, true), (149, true), (165, true), (177, true), (37, false), (68, false), (96, false), (150, false), (14, true)] {
        assert_eq!(ApConfig::parse(&format!("chan={ch}")).is_ok(), ok, "channel {ch}");
    }
    assert!(band5(36) && !band5(13));
}

#[test]
fn qos_data_with_the_order_bit_carries_an_ht_control_field() {
    // an HE station's QoS data with +HTC: four bytes of HT Control after QoS Control
    let mut frame = station_frame(0x8188, &[0, 0, 0xde, 0xad, 0xbe, 0xef]);
    frame.extend_from_slice(&[0xaa, 0xaa, 3, 0, 0, 0, 0x08, 0, 1, 2, 3]);
    assert_eq!(data_header_len(0x8188), 30);
    assert_eq!(data_to_eth(&frame).unwrap()[12..], [0x08, 0, 1, 2, 3]);
}

/// An HE access point (the openwrt-mt7915 profile) advertises HE Capabilities and HE Operation,
/// and takes the highest HE MCS from the station's Rx HE-MCS map; in 5 GHz it offers no DSSS rates
/// and leaves out the DS Parameter Set.
#[test]
fn an_he_access_point_advertises_he_and_learns_the_stations_he_mcs() {
    let mut cfg = config();
    cfg.profile = super::profile::OPENWRT_MT7915;
    let mut ap = VirtualAp::new(cfg.clone(), false);
    ap.next_beacon_us = u64::MAX;
    let mut f = Vec::new();
    ap.clone_ies_for_test(&mut f);
    let e = ies(&f, 0);
    assert!(e.iter().any(|(id, d)| *id == 255 && d[0] == 35 && d.len() == 22), "HE Capabilities");
    assert!(e.iter().any(|(id, d)| *id == 255 && d[0] == 36 && d[5..7] == [0xfc, 0xff]), "HE Operation, basic HE-MCS 0-7");
    // association with WMM, HT (MCS 0-7, short GI 20) and HE (Rx map 0xfffc: MCS 0-7 on one stream)
    ap.on_station_tx(&station_frame(11 << 4, &[0, 0, 1, 0, 0, 0]), 0);
    let mut req = vec![0x31, 0, 10, 0];
    req.extend_from_slice(&[221, 7, 0x00, 0x50, 0xf2, 2, 0, 1, 0]);
    req.extend_from_slice(&[45, 26, 0x20, 0, 0x03, 0xff]); req.extend_from_slice(&[0; 22]);
    req.extend_from_slice(&[255, 22, 35, 0, 0, 0, 0, 0, 0]); req.extend_from_slice(&[0; 11]); req.extend_from_slice(&[0xfc, 0xff, 0xfc, 0xff]);
    ap.on_station_tx(&station_frame(0, &req), 0);
    assert_eq!(ap.sta_caps.he_mcs_max, Some(7));
    assert!(ap.sta_caps.sgi20 && ap.sta_caps.ht && !ap.sta_caps.band5);
    let resp = ap.queue.iter().find(|f| f.frame[0] == 0x10).unwrap().frame.clone();
    assert!(ies(&resp, 30).iter().any(|(id, d)| *id == 255 && d[0] == 35), "HE Capabilities in the response");
    // the same access point in 5 GHz
    cfg.channel = 36;
    let ap5 = VirtualAp::new(cfg, false);
    let mut b = Vec::new();
    ap5.common_ies_for_test(&mut b);
    let e = ies(&b, 0);
    assert_eq!(e.iter().find(|(id, _)| *id == 1).map(|(_, d)| d.to_vec()), Some(vec![0x8c, 0x12, 0x98, 0x24, 0xb0, 0x48, 0x60, 0x6c]));
    assert!(!e.iter().any(|(id, _)| *id == 3 || *id == 50), "no DS Parameter Set, no extended rates");
}

/// The group key handshake: message 1 under both keys, again until message 2 comes; then the new key
/// under the other key ID. A station that never answers is deauthenticated (reason 16).
#[test]
fn a_group_rekey_changes_the_key_and_its_id_once_the_station_confirms() {
    let mut cfg = config();
    cfg.psk = Some("esp32sim-pass".into());
    let mut ap = VirtualAp::new(cfg, false);
    ap.next_beacon_us = u64::MAX;
    assert!(ap.rekey_group(0).is_err(), "no station yet");
    (ap.wpa.state, ap.state, ap.sta) = (WpaState::Installed, StaState::Associated, [2, 3, 4, 5, 6, 7]);
    ap.wpa.kck_kek = Some([7; 32]);
    let old = ap.wpa.gtk;
    let group_id = |ap: &mut VirtualAp| ap.data_from_ds(&[0xff; 14]).unwrap()[27] >> 6;
    assert_eq!(group_id(&mut ap), 1);
    ap.rekey_group(1_000_000).unwrap();
    let m1 = ap.step(1_000_000).remove(0).frame;
    assert_eq!(m1[1] & 0x40, 0x40, "protected");
    assert_eq!(&m1[40 + 5..40 + 7], &0x1382u16.to_be_bytes(), "group key, ACK, MIC, secure, encrypted key data");
    assert_eq!(group_id(&mut ap), 1, "the old key until the station has the new one");
    assert_eq!(ap.step(1_100_000).len(), 1, "message 1 again");
    let mut m2 = eapol_message4();
    m2[5..7].copy_from_slice(&0x0302u16.to_be_bytes());
    send_eapol(&mut ap, &signed(m2, &[7; 16]));
    assert_eq!(group_id(&mut ap), 2);
    assert!(ap.wpa.gtk != old && ap.wpa.rekey.is_none());
    ap.rekey_group(2_000_000).unwrap();
    for t in (2_000_000..6_000_000).step_by(1_000) { ap.step(t); }
    assert_eq!(ap.state, StaState::Idle, "deauthenticated");
}

/// A data frame held for a dozing station (no QoS data: EAPOL, a group frame) leaves the beacons
/// going, or the station would never hear that it waits.
#[test]
fn held_data_does_not_stop_the_beacons() {
    let mut ap = VirtualAp::new(config(), false);
    ap.queue.push(AirFrame { at_us: u64::MAX, frame: vec![0x08; 40] });
    assert_eq!((0..1_000).map(|ms| ap.step(ms * 1_000).len()).sum::<usize>(), 9, "one every 102.4 ms from 100 ms on");
}
