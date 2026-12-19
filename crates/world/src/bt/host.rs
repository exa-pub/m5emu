//! The phone's host above the link: L2CAP channels and signalling (Core v5.4 Vol 3 Part A), an
//! SDP client and a server that offers nothing (Vol 3 Part B), an RFCOMM client with credit-based
//! flow control for the serial port profile, AVDTP as the source of an SBC stream (A2DP) and an
//! AVRCP target that answers every command NOT IMPLEMENTED.
//!
//! Constants and layouts are Bluedroid's, the device's own host, at ESP-IDF v5.5
//! (`components/bt/host/bluedroid/stack/include/stack/{l2cdefs,sdpdefs,rfcdefs,a2d_sbc}.h`,
//! `stack/avdt/include/avdt_defs.h`, `stack/rfcomm/rfc_utils.c`;
//! <https://github.com/espressif/esp-idf/tree/8c750b088c7cd857d079c0eeb495da199b359461/components/bt/host/bluedroid/stack>).

use super::sbc::{Allocation, ChannelMode, SbcConfig, SbcEncoder};
use std::collections::VecDeque;

/// The channels the phone keeps open with the device at most (**guess**: phones refuse a
/// connection with "no resources" at some count; the device needs about five).
const MAX_CHANNELS: usize = 16;
// L2CAP (l2cdefs.h)
const SIG_CID: u16 = 1;
const CMD_REJECT: u8 = 0x01;
const CONN_REQ: u8 = 0x02;
const CONN_RSP: u8 = 0x03;
const CONFIG_REQ: u8 = 0x04;
const CONFIG_RSP: u8 = 0x05;
const DISC_REQ: u8 = 0x06;
const DISC_RSP: u8 = 0x07;
const ECHO_REQ: u8 = 0x08;
const ECHO_RSP: u8 = 0x09;
const INFO_REQ: u8 = 0x0a;
const INFO_RSP: u8 = 0x0b;
const CFG_TYPE_MTU: u8 = 0x01;
/// PSMs (`BT_PSM_*`, sdpdefs.h)
pub const PSM_SDP: u16 = 0x0001;
pub const PSM_RFCOMM: u16 = 0x0003;
pub const PSM_AVCTP: u16 = 0x0017;
pub const PSM_AVDTP: u16 = 0x0019;
/// The MTU the phone receives.
const OWN_MTU: u16 = 1021;

// SDP PDUs and UUIDs (sdpdefs.h)
const SDP_ERROR_RSP: u8 = 0x01;
const SDP_SERVICE_SEARCH_REQ: u8 = 0x02;
const SDP_SERVICE_SEARCH_RSP: u8 = 0x03;
const SDP_SERVICE_ATTR_REQ: u8 = 0x04;
const SDP_SERVICE_ATTR_RSP: u8 = 0x05;
const SDP_SEARCH_ATTR_REQ: u8 = 0x06;
const SDP_SEARCH_ATTR_RSP: u8 = 0x07;
const UUID_SERIAL_PORT: u16 = 0x1101;
const UUID_PROTOCOL_RFCOMM: u16 = 0x0003;

// RFCOMM (rfcdefs.h)
const RF_SABM: u8 = 0x2f;
const RF_UA: u8 = 0x63;
const RF_DM: u8 = 0x0f;
const RF_DISC: u8 = 0x43;
const RF_UIH: u8 = 0xef;
const RF_PF: u8 = 0x10;
const MX_PN: u8 = 0x80;
const MX_MSC: u8 = 0xe0;
const PN_CBFC_I: u8 = 0xf0;
const MSC_SIGNALS: u8 = 0x01 | 0x04 | 0x08 | 0x80; // EA, RTC, RTR, DV
const RF_FRAME: u16 = 330;

// AVDTP (avdt_defs.h)
const AVDT_DISCOVER: u8 = 1;
const AVDT_GETCAP: u8 = 2;
const AVDT_SETCONFIG: u8 = 3;
const AVDT_OPEN: u8 = 6;
const AVDT_START: u8 = 7;
const AVDT_CLOSE: u8 = 8;
const AVDT_SUSPEND: u8 = 9;
const AVDT_MSG_CMD: u8 = 0;
const AVDT_MSG_GRJ: u8 = 1;
const AVDT_MSG_RSP: u8 = 2;
const AVDT_CAT_TRANS: u8 = 1;
const AVDT_CAT_CODEC: u8 = 7;
/// The phone's own stream endpoint.
const INT_SEID: u8 = 1;

/// The phone's SBC stream (a2d_sbc.h): 44.1 kHz stereo, 16 blocks, 8 subbands, loudness, and a
/// bitpool of 35, the A2DP specification's recommended "middle quality" for 44.1 kHz stereo
/// (**guess** at what a phone picks), capped at the sink's maximum.
const SBC_FREQ_44: u8 = 0x20;
const SBC_CH_STEREO: u8 = 0x02;
const SBC_BLOCKS_16: u8 = 0x10;
const SBC_SUBBANDS_8: u8 = 0x04;
const SBC_ALLOC_LOUDNESS: u8 = 0x01;
const BITPOOL: u8 = 35;

#[derive(Clone, Debug, emu_snap::Snap)]
struct Chan { psm: u16, lcid: u16, rcid: u16, our_cfg: bool, their_cfg: bool, mtu: u16, initiated: bool }
impl Chan { fn open(&self) -> bool { self.rcid != 0 && self.our_cfg && self.their_cfg } }

#[derive(Clone, Debug, PartialEq, emu_snap::Snap)]
enum Rf { Idle, MuxStarting, PnSent, DlcStarting, Open }

#[derive(Clone, Debug, PartialEq, emu_snap::Snap)]
enum Av { Idle, Discovering, GettingCaps, Configuring, Opening, MediaChannel, Open, Starting, Streaming, Suspending }

#[derive(emu_snap::Snap)]
struct Media { enc: SbcEncoder, hz: f64, start_us: u64, until_us: u64, frames: u64, seq: u16, phase: f64 }

#[derive(emu_snap::Snap)]
pub struct Host {
    pub started: bool,
    pub log: Vec<String>,
    debug: bool,
    out: Vec<Vec<u8>>,
    commands: VecDeque<String>,
    chans: Vec<Chan>,
    next_cid: u16,
    ident: u8,
    // SDP client
    sdp_tid: u16,
    sdp_query: Option<u16>,
    sdp_cont: Vec<u8>,
    sdp_answer: Vec<u8>,
    spp_channel: Option<u8>,
    // RFCOMM
    rf: Rf,
    rf_dlci: u8,
    rf_credits: u16,
    rf_given: u16,
    pub spp_received: Vec<u8>,
    // AVDTP
    av: Av,
    av_label: u8,
    acp_seid: u8,
    sink_max_bitpool: u8,
    media: Option<Media>,
    pub media_packets: u64,
    /// AV/C commands the device's controller sent
    pub avrcp_commands: u64,
    /// the time of the last step, for what a frame from the device sets going
    now_us: u64,
}

impl Host {
    pub fn new(debug: bool) -> Self {
        Host { started: false, log: Vec::new(), debug, out: Vec::new(), commands: VecDeque::new(), chans: Vec::new(), next_cid: 0x40, ident: 0,
            sdp_tid: 0, sdp_query: None, sdp_cont: Vec::new(), sdp_answer: Vec::new(), spp_channel: None, rf: Rf::Idle, rf_dlci: 0,
            rf_credits: 0, rf_given: 0, spp_received: Vec::new(), av: Av::Idle, av_label: 0, acp_seid: 0, sink_max_bitpool: 53,
            media: None, media_packets: 0, avrcp_commands: 0, now_us: 0 }
    }
    pub fn queue(&mut self, command: String) { self.commands.push_back(command); }
    /// The link is up: run what was asked for meanwhile.
    pub fn start(&mut self) -> Vec<Vec<u8>> {
        self.started = true;
        self.kick(self.now_us);
        std::mem::take(&mut self.out)
    }
    pub fn command(&mut self, text: &str, now_us: u64) -> Result<String, String> {
        let w: Vec<&str> = text.split_whitespace().collect();
        match w.as_slice() {
            ["spp"] | ["a2dp"] | ["stop"] | ["send", ..] => {}
            ["play", "tone", hz, rest @ ..] => {
                hz.parse::<f64>().map_err(|_| "play tone HZ [SECONDS]")?;
                if let Some(s) = rest.first() { s.parse::<f64>().map_err(|_| "play tone HZ [SECONDS]")?; }
            }
            _ => return Err(format!("{text}?")),
        }
        self.commands.push_back(text.to_string());
        self.now_us = self.now_us.max(now_us);
        self.kick(now_us);
        Ok(format!("{text}: queued"))
    }

    fn l2cap(&mut self, cid: u16, payload: &[u8]) {
        let mut f = (payload.len() as u16).to_le_bytes().to_vec();
        f.extend_from_slice(&cid.to_le_bytes());
        f.extend_from_slice(payload);
        self.out.push(f);
    }
    fn signal(&mut self, code: u8, ident: Option<u8>, data: &[u8]) {
        let id = ident.unwrap_or_else(|| { self.ident = self.ident % 255 + 1; self.ident });
        let mut p = vec![code, id];
        p.extend_from_slice(&(data.len() as u16).to_le_bytes());
        p.extend_from_slice(data);
        self.l2cap(SIG_CID, &p);
    }
    /// A channel ID of the dynamic range (0x0040-0xFFFF, Vol 3 Part A 2.1) no open channel uses.
    fn new_cid(&mut self) -> u16 {
        loop {
            let cid = self.next_cid;
            self.next_cid = if cid == 0xffff { 0x40 } else { cid + 1 };
            if !self.chans.iter().any(|c| c.lcid == cid) { return cid; }
        }
    }
    fn chan(&self, psm: u16) -> Option<&Chan> { self.chans.iter().find(|c| c.psm == psm && c.rcid != 0 || c.psm == psm && c.initiated) }
    fn open_chan(&self, psm: u16) -> Option<Chan> { self.chans.iter().find(|c| c.psm == psm && c.open()).cloned() }
    /// Connect an L2CAP channel to `psm` (Vol 3 Part A 4.2).
    fn connect(&mut self, psm: u16) {
        let lcid = self.new_cid();
        self.chans.push(Chan { psm, lcid, rcid: 0, our_cfg: false, their_cfg: false, mtu: 672, initiated: true });
        let mut d = psm.to_le_bytes().to_vec();
        d.extend_from_slice(&lcid.to_le_bytes());
        self.signal(CONN_REQ, None, &d);
    }
    fn configure(&mut self, rcid: u16) {
        let mut d = rcid.to_le_bytes().to_vec();
        d.extend_from_slice(&[0, 0, CFG_TYPE_MTU, 2]);
        d.extend_from_slice(&OWN_MTU.to_le_bytes());
        self.signal(CONFIG_REQ, None, &d);
    }
    fn disconnect(&mut self, psm: u16) {
        if let Some(c) = self.open_chan(psm) {
            let mut d = c.rcid.to_le_bytes().to_vec();
            d.extend_from_slice(&c.lcid.to_le_bytes());
            self.signal(DISC_REQ, None, &d);
            self.chans.retain(|x| x.lcid != c.lcid);
        }
    }

    /// An L2CAP frame from the device; returns what the phone sends back.
    pub fn l2cap_rx(&mut self, frame: &[u8]) -> Vec<Vec<u8>> {
        // shorter than the basic header (length, channel ID; Vol 3 Part A 3.1): not a frame
        if frame.len() < 4 { return Vec::new(); }
        let cid = u16::from_le_bytes([frame[2], frame[3]]);
        let payload = &frame[4..];
        if cid == SIG_CID {
            let mut p = payload;
            while p.len() >= 4 {
                let len = u16::from_le_bytes([p[2], p[3]]) as usize;
                if p.len() < 4 + len { break; }
                self.signalling(p[0], p[1], &p[4..4 + len]);
                p = &p[4 + len..];
            }
        } else if let Some(c) = self.chans.iter().find(|c| c.lcid == cid).cloned() {
            match c.psm {
                PSM_SDP if c.initiated => self.sdp_client_rx(payload),
                PSM_SDP => self.sdp_server_rx(&c, payload),
                PSM_RFCOMM => self.rfcomm_rx(payload),
                PSM_AVDTP if self.chans.iter().find(|x| x.psm == PSM_AVDTP).map(|x| x.lcid) == Some(cid) => self.avdtp_rx(payload),
                PSM_AVCTP => self.avctp_rx(&c, payload),
                _ => {}
            }
        }
        self.kick(self.now_us);
        std::mem::take(&mut self.out)
    }

    fn signalling(&mut self, code: u8, id: u8, d: &[u8]) {
        let u16_at = |i: usize| d.get(i..i + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
        match code {
            CONN_REQ => {
                // the device connects to the phone (AVRCP's control channel, SDP): accepted
                let (psm, scid) = (u16_at(0), u16_at(2));
                if self.chans.len() >= MAX_CHANNELS {
                    // Connection refused - no resources available (Vol 3 Part A 4.3)
                    let mut r = 0u16.to_le_bytes().to_vec();
                    r.extend_from_slice(&scid.to_le_bytes());
                    r.extend_from_slice(&[4, 0, 0, 0]);
                    self.signal(CONN_RSP, Some(id), &r);
                    return;
                }
                let lcid = self.new_cid();
                self.chans.push(Chan { psm, lcid, rcid: scid, our_cfg: false, their_cfg: false, mtu: 672, initiated: false });
                let mut r = lcid.to_le_bytes().to_vec();
                r.extend_from_slice(&scid.to_le_bytes());
                r.extend_from_slice(&[0, 0, 0, 0]);
                self.signal(CONN_RSP, Some(id), &r);
                self.configure(scid);
                self.log.push(format!("l2cap: the device opened PSM 0x{psm:04x}"));
            }
            CONN_RSP => {
                let (dcid, scid, result) = (u16_at(0), u16_at(2), u16_at(4));
                if result == 1 { return; } // pending
                if let Some(c) = self.chans.iter_mut().find(|c| c.lcid == scid) {
                    if result == 0 { c.rcid = dcid; } else { self.log.push(format!("l2cap: connection to PSM 0x{:04x} refused ({result})", c.psm)); }
                }
                if result == 0 { self.configure(dcid); } else { self.chans.retain(|c| c.lcid != scid); }
            }
            CONFIG_REQ => {
                let dcid = u16_at(0);
                let mut opts = &d[4.min(d.len())..];
                let mut mtu = 672;
                while opts.len() >= 2 {
                    let (t, l) = (opts[0] & 0x7f, opts[1] as usize);
                    if t == CFG_TYPE_MTU && l == 2 && opts.len() >= 4 { mtu = u16::from_le_bytes([opts[2], opts[3]]); }
                    opts = &opts[(2 + l).min(opts.len())..];
                }
                let Some(c) = self.chans.iter_mut().find(|c| c.lcid == dcid) else { return };
                c.their_cfg = true;
                c.mtu = mtu;
                let mut r = c.rcid.to_le_bytes().to_vec();
                r.extend_from_slice(&[0, 0, 0, 0]);
                self.signal(CONFIG_RSP, Some(id), &r);
                self.channel_opened(dcid);
            }
            CONFIG_RSP => {
                let (scid, result) = (u16_at(0), u16_at(4));
                if let Some(c) = self.chans.iter_mut().find(|c| c.lcid == scid) { c.our_cfg = result == 0; }
                self.channel_opened(scid);
            }
            DISC_REQ => {
                let (dcid, scid) = (u16_at(0), u16_at(2));
                self.signal(DISC_RSP, Some(id), &d[..4.min(d.len())]);
                if let Some(c) = self.chans.iter().find(|c| c.lcid == dcid) {
                    self.log.push(format!("l2cap: the device closed PSM 0x{:04x}", c.psm));
                    if c.psm == PSM_RFCOMM { self.rf = Rf::Idle; }
                }
                let _ = scid;
                self.chans.retain(|c| c.lcid != dcid);
            }
            DISC_RSP | CMD_REJECT | ECHO_RSP | INFO_RSP => {}
            ECHO_REQ => self.signal(ECHO_RSP, Some(id), d),
            INFO_REQ => {
                // extended features: none beyond basic mode; fixed channels: signalling only
                let t = u16_at(0);
                let mut r = t.to_le_bytes().to_vec();
                match t {
                    2 => { r.extend_from_slice(&[0, 0]); r.extend_from_slice(&[0, 0, 0, 0]); }
                    3 => { r.extend_from_slice(&[0, 0]); r.extend_from_slice(&[0x02, 0, 0, 0, 0, 0, 0, 0]); }
                    _ => r.extend_from_slice(&[1, 0]),
                }
                self.signal(INFO_RSP, Some(id), &r);
            }
            _ => self.signal(CMD_REJECT, Some(id), &[0, 0]),
        }
    }

    /// A channel finished its configuration both ways: the protocol on it begins.
    fn channel_opened(&mut self, lcid: u16) {
        let Some(c) = self.chans.iter().find(|c| c.lcid == lcid && c.open()).cloned() else { return };
        if !c.initiated { return; }
        if self.debug { self.log.push(format!("l2cap: PSM 0x{:04x} open (cid 0x{:04x}, MTU {})", c.psm, c.rcid, c.mtu)); }
        match c.psm {
            PSM_SDP => self.sdp_request(c.rcid),
            PSM_RFCOMM => { self.rf = Rf::MuxStarting; self.rf_frame(0, RF_SABM | RF_PF, true, &[]); }
            PSM_AVDTP if self.av == Av::Idle => { self.av = Av::Discovering; self.avdtp_cmd(AVDT_DISCOVER, &[]); }
            PSM_AVDTP if self.av == Av::MediaChannel => {
                self.av = Av::Open;
                self.log.push("a2dp: stream open".into());
            }
            _ => {}
        }
    }

    /// The next step towards the first command asked for.
    fn kick(&mut self, now_us: u64) {
        if !self.started { return; }
        for _ in 0..4 {
            let Some(cmd) = self.commands.front().cloned() else { return };
            let w: Vec<&str> = cmd.split_whitespace().collect();
            let done = match w.as_slice() {
                ["spp"] => self.want_spp(),
                ["send", ..] => {
                    if self.want_spp() {
                        let mut text = cmd["send".len()..].trim_start().as_bytes().to_vec();
                        text.extend_from_slice(b"\r\n");
                        self.spp_send(&text);
                        true
                    } else { false }
                }
                ["a2dp"] => self.want_a2dp(),
                ["play", "tone", hz, rest @ ..] => {
                    if !self.want_a2dp() { false } else if self.av == Av::Open {
                        self.av = Av::Starting;
                        let secs: f64 = rest.first().and_then(|s| s.parse().ok()).unwrap_or(10.0);
                        let hz: f64 = hz.parse().unwrap_or(440.0);
                        self.media = Some(Media { enc: SbcEncoder::new(self.sbc_config()), hz, start_us: now_us, until_us: (secs * 1e6) as u64, frames: 0, seq: 0, phase: 0.0 });
                        self.avdtp_cmd(AVDT_START, &[self.acp_seid << 2]);
                        true
                    } else { false }
                }
                ["stop"] => {
                    if self.av == Av::Streaming { self.av = Av::Suspending; self.avdtp_cmd(AVDT_SUSPEND, &[self.acp_seid << 2]); }
                    true
                }
                _ => true,
            };
            if !done { return; }
            self.commands.pop_front();
        }
    }
    fn sbc_config(&self) -> SbcConfig {
        SbcConfig { sample_rate: 44_100, channel_mode: ChannelMode::Stereo, blocks: 16, subbands: 8, allocation: Allocation::Loudness, bitpool: BITPOOL.min(self.sink_max_bitpool) }
    }

    // ---------------------------------------------------------------- SDP
    /// Whether the serial port channel is open; if not, the next step to it (an SDP search for
    /// the Serial Port class, then RFCOMM).
    fn want_spp(&mut self) -> bool {
        if self.rf == Rf::Open { return true; }
        if self.rf != Rf::Idle { return false; }
        match self.spp_channel {
            None if self.sdp_query.is_none() && self.chan(PSM_SDP).is_none() => { self.sdp_query = Some(UUID_SERIAL_PORT); self.connect(PSM_SDP); }
            Some(_) if self.chan(PSM_RFCOMM).is_none() => self.connect(PSM_RFCOMM),
            _ => {}
        }
        false
    }
    /// ServiceSearchAttributeRequest (Vol 3 Part B 4.7.1): the class's UUID, every attribute.
    fn sdp_request(&mut self, rcid: u16) {
        let Some(uuid) = self.sdp_query else { return };
        self.sdp_tid = self.sdp_tid.wrapping_add(1);
        let mut params = vec![0x35, 3, 0x19];
        params.extend_from_slice(&uuid.to_be_bytes());
        params.extend_from_slice(&0x0400u16.to_be_bytes());
        params.extend_from_slice(&[0x35, 5, 0x0a, 0, 0, 0xff, 0xff]);
        if self.sdp_cont.is_empty() { params.push(0); } else { params.push(self.sdp_cont.len() as u8); params.extend_from_slice(&self.sdp_cont); }
        let mut pdu = vec![SDP_SEARCH_ATTR_REQ];
        pdu.extend_from_slice(&self.sdp_tid.to_be_bytes());
        pdu.extend_from_slice(&(params.len() as u16).to_be_bytes());
        pdu.extend_from_slice(&params);
        self.l2cap(rcid, &pdu);
    }
    fn sdp_client_rx(&mut self, p: &[u8]) {
        if p.len() < 7 || p[0] != SDP_SEARCH_ATTR_RSP {
            self.log.push("sdp: error response".into());
            self.sdp_query = None;
            self.disconnect(PSM_SDP);
            return;
        }
        let count = u16::from_be_bytes([p[5], p[6]]) as usize;
        let lists = &p[7..(7 + count).min(p.len())];
        self.sdp_answer.extend_from_slice(lists);
        let cont = p.get(7 + count..).unwrap_or(&[]);
        let cont_len = cont.first().copied().unwrap_or(0) as usize;
        if cont_len > 0 {
            self.sdp_cont = cont[1..(1 + cont_len).min(cont.len())].to_vec();
            if let Some(c) = self.open_chan(PSM_SDP) { self.sdp_request(c.rcid); }
            return;
        }
        self.sdp_cont.clear();
        let answer = std::mem::take(&mut self.sdp_answer);
        // the RFCOMM server channel: UUID16 0x0003 followed by a uint8 in a protocol descriptor
        let ch = answer.windows(5).find(|w| w[0] == 0x19 && u16::from_be_bytes([w[1], w[2]]) == UUID_PROTOCOL_RFCOMM && w[3] == 0x08).map(|w| w[4]);
        match ch {
            Some(ch) => { self.spp_channel = Some(ch); self.log.push(format!("sdp: serial port on RFCOMM channel {ch}")); }
            None => { self.log.push("sdp: no serial port service".into()); self.commands.retain(|c| c != "spp" && !c.starts_with("send")); }
        }
        self.sdp_query = None;
        self.disconnect(PSM_SDP);
    }
    /// The phone's SDP server (Vol 3 Part B 4): two records, an A2DP source on AVDTP and an AVRCP
    /// target on AVCTP (UUIDs `UUID_SERVCLASS_*`, sdpdefs.h). A search matches a record that
    /// holds every 16-bit UUID of its pattern; every attribute of a matching record is returned,
    /// whatever ranges were asked for.
    fn sdp_server_rx(&mut self, c: &Chan, p: &[u8]) {
        if p.len() < 5 { return; }
        let tid = [p[1], p[2]];
        let params = &p[5..];
        let records = sdp_records();
        let matching = |pat: &[u16]| -> Vec<(u32, Vec<u8>)> {
            records.iter().filter(|(_, r)| !pat.is_empty() && pat.iter().all(|u| r.windows(3).any(|w| w[0] == 0x19 && u16::from_be_bytes([w[1], w[2]]) == *u))).cloned().collect()
        };
        let (code, out): (u8, Vec<u8>) = match p[0] {
            SDP_SERVICE_SEARCH_REQ => {
                let found = matching(&sdp_pattern(params));
                let mut o = (found.len() as u16).to_be_bytes().to_vec();
                o.extend_from_slice(&(found.len() as u16).to_be_bytes());
                for (h, _) in &found { o.extend_from_slice(&h.to_be_bytes()); }
                o.push(0);
                (SDP_SERVICE_SEARCH_RSP, o)
            }
            SDP_SERVICE_ATTR_REQ => {
                let h = params.get(..4).map_or(0, |b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]));
                let rec = records.iter().find(|(x, _)| *x == h).map(|(_, r)| r.clone()).unwrap_or_else(|| vec![0x35, 0]);
                let mut o = (rec.len() as u16).to_be_bytes().to_vec();
                o.extend_from_slice(&rec);
                o.push(0);
                (SDP_SERVICE_ATTR_RSP, o)
            }
            SDP_SEARCH_ATTR_REQ => {
                let found = matching(&sdp_pattern(params));
                let body: Vec<u8> = found.iter().flat_map(|(_, r)| r.clone()).collect();
                let lists = des(&body);
                let mut o = (lists.len() as u16).to_be_bytes().to_vec();
                o.extend_from_slice(&lists);
                o.push(0);
                (SDP_SEARCH_ATTR_RSP, o)
            }
            _ => (SDP_ERROR_RSP, vec![0, 3]),
        };
        let mut pdu = vec![code, tid[0], tid[1]];
        pdu.extend_from_slice(&(out.len() as u16).to_be_bytes());
        pdu.extend_from_slice(&out);
        self.l2cap(c.rcid, &pdu);
    }

    // ---------------------------------------------------------------- RFCOMM
    /// A frame (TS 07.10 5.2 as RFCOMM uses it): address (EA, C/R, DLCI), control, length, the
    /// information, FCS over address and control (UIH) or address, control and length.
    fn rf_frame(&mut self, dlci: u8, control: u8, command: bool, info: &[u8]) {
        let Some(c) = self.open_chan(PSM_RFCOMM) else { return };
        // the phone began the multiplexer: its commands carry C/R 1, its responses 0 (RFCOMM_CR)
        let mut f = vec![1 | (u8::from(command) << 1) | dlci << 2, control];
        if info.len() < 128 { f.push((info.len() as u8) << 1 | 1); } else { f.extend_from_slice(&((info.len() as u16) << 1).to_le_bytes()); }
        let fcs_len = if control & !RF_PF == RF_UIH { 2 } else { f.len() };
        let fcs = fcs(&f[..fcs_len]);
        f.extend_from_slice(info);
        f.push(fcs);
        self.l2cap(c.rcid, &f);
    }
    fn rf_uih(&mut self, dlci: u8, credits: Option<u8>, info: &[u8]) {
        let Some(c) = self.open_chan(PSM_RFCOMM) else { return };
        let mut f = vec![1 | 2 | dlci << 2, RF_UIH | if credits.is_some() { RF_PF } else { 0 }];
        if info.len() < 128 { f.push((info.len() as u8) << 1 | 1); } else { f.extend_from_slice(&((info.len() as u16) << 1).to_le_bytes()); }
        let fcs = fcs(&f[..2]);
        if let Some(n) = credits { f.push(n); }
        f.extend_from_slice(info);
        f.push(fcs);
        self.l2cap(c.rcid, &f);
    }
    /// A multiplexer control command on DLCI 0: type (EA, C/R), length, value.
    fn rf_mx(&mut self, kind: u8, command: bool, value: &[u8]) {
        let mut info = vec![kind | 1 | (u8::from(command) << 1), (value.len() as u8) << 1 | 1];
        info.extend_from_slice(value);
        self.rf_uih(0, None, &info);
    }
    fn rfcomm_rx(&mut self, f: &[u8]) {
        if f.len() < 4 { return; }
        let (dlci, control) = (f[0] >> 2, f[1] & !RF_PF);
        let (len, mut at) = if f[2] & 1 != 0 { ((f[2] >> 1) as usize, 3) } else { ((u16::from_le_bytes([f[2], f[3]]) >> 1) as usize, 4) };
        match control {
            RF_UA if dlci == 0 && self.rf == Rf::MuxStarting => {
                // parameter negotiation for the serial port's DLC: credit-based flow control, 7 credits
                let Some(ch) = self.spp_channel else { return };
                self.rf_dlci = ch << 1;
                self.rf = Rf::PnSent;
                let mut pn = vec![self.rf_dlci, PN_CBFC_I, 0, 0];
                pn.extend_from_slice(&RF_FRAME.to_le_bytes());
                pn.extend_from_slice(&[0, 7]);
                self.rf_given = 7;
                self.rf_mx(MX_PN, true, &pn);
            }
            RF_UA if dlci == self.rf_dlci && self.rf == Rf::DlcStarting => {
                self.rf = Rf::Open;
                self.rf_mx(MX_MSC, true, &[self.rf_dlci << 2 | 3, MSC_SIGNALS]);
                self.log.push(format!("spp: connected on channel {}", self.rf_dlci >> 1));
            }
            RF_DM => { self.log.push(format!("rfcomm: DLCI {dlci} refused")); self.rf = Rf::Idle; self.commands.clear(); }
            RF_SABM | RF_DISC => self.rf_frame(dlci, RF_UA | RF_PF, false, &[]),
            RF_UIH => {
                if control != f[1] && dlci != 0 {
                    // a credit byte before the information
                    self.rf_credits += u16::from(f[at]);
                    at += 1;
                }
                let info = f.get(at..at + len).unwrap_or(&[]).to_vec();
                if dlci == 0 { self.rf_mux_rx(&info); return; }
                if info.is_empty() { return; }
                self.spp_received.extend_from_slice(&info);
                self.log.push(format!("spp: received \"{}\"", String::from_utf8_lossy(&info).trim_end()));
                self.rf_given = self.rf_given.saturating_sub(1);
                if self.rf_given < 3 { self.rf_given += 4; self.rf_uih(self.rf_dlci, Some(4), &[]); }
            }
            _ => {}
        }
    }
    fn rf_mux_rx(&mut self, info: &[u8]) {
        if info.len() < 2 { return; }
        let (kind, command, len) = (info[0] & !3, info[0] & 2 != 0, (info[1] >> 1) as usize);
        let value = info.get(2..2 + len).unwrap_or(&[]).to_vec();
        match kind {
            MX_PN if !command && self.rf == Rf::PnSent => {
                self.rf_credits = u16::from(value.get(7).copied().unwrap_or(0));
                self.rf = Rf::DlcStarting;
                let dlci = self.rf_dlci;
                self.rf_frame(dlci, RF_SABM | RF_PF, true, &[]);
            }
            MX_MSC if command => self.rf_mx(MX_MSC, false, &value),
            _ if command => self.rf_mx(kind, false, &value),
            _ => {}
        }
    }
    fn spp_send(&mut self, data: &[u8]) {
        if self.rf_credits == 0 { self.log.push("spp: no credits, the line is dropped".into()); return; }
        self.rf_credits -= 1;
        let dlci = self.rf_dlci;
        self.rf_uih(dlci, None, data);
        self.log.push(format!("spp: sent \"{}\"", String::from_utf8_lossy(data).trim_end()));
    }

    // ---------------------------------------------------------------- AVDTP
    fn want_a2dp(&mut self) -> bool {
        match self.av {
            Av::Idle if self.chan(PSM_AVDTP).is_none() => { self.connect(PSM_AVDTP); false }
            Av::Open | Av::Streaming | Av::Starting | Av::Suspending => true,
            _ => false,
        }
    }
    fn avdtp_cmd(&mut self, signal: u8, params: &[u8]) {
        let Some(c) = self.chans.iter().find(|c| c.psm == PSM_AVDTP && c.open()).cloned() else { return };
        self.av_label = (self.av_label + 1) & 15;
        let mut p = vec![self.av_label << 4 | AVDT_MSG_CMD, signal];
        p.extend_from_slice(params);
        self.l2cap(c.rcid, &p);
    }
    fn avdtp_rx(&mut self, p: &[u8]) {
        if p.len() < 2 { return; }
        let (label, msg, signal, d) = (p[0] >> 4, p[0] & 3, p[1] & 0x3f, &p[2..]);
        if msg == AVDT_MSG_CMD {
            // the device's own commands (a delay report, ...): a general reject
            let Some(c) = self.chans.iter().find(|c| c.psm == PSM_AVDTP && c.open()).cloned() else { return };
            self.l2cap(c.rcid, &[label << 4 | AVDT_MSG_GRJ, signal]);
            return;
        }
        if msg != AVDT_MSG_RSP {
            self.log.push(format!("a2dp: signal {signal} rejected ({})", super::hex(d)));
            self.av = Av::Idle;
            return;
        }
        match signal {
            AVDT_DISCOVER => {
                // the first audio sink not in use (ACP SEID, in use, media type 0 audio, TSEP 1 sink)
                let sep = d.chunks(2).find(|s| s.len() == 2 && s[0] & 2 == 0 && s[1] >> 4 == 0 && s[1] & 8 != 0);
                let Some(s) = sep else { self.log.push("a2dp: the device has no free audio sink".into()); self.av = Av::Idle; return };
                self.acp_seid = s[0] >> 2;
                self.av = Av::GettingCaps;
                self.avdtp_cmd(AVDT_GETCAP, &[self.acp_seid << 2]);
            }
            AVDT_GETCAP => {
                let mut caps = d;
                while caps.len() >= 2 {
                    let (cat, len) = (caps[0], caps[1] as usize);
                    let v = caps.get(2..2 + len).unwrap_or(&[]);
                    if cat == AVDT_CAT_CODEC && v.len() >= 6 && v[1] == 0 { self.sink_max_bitpool = v[5].max(2); }
                    caps = &caps[(2 + len).min(caps.len())..];
                }
                self.av = Av::Configuring;
                let bitpool = BITPOOL.min(self.sink_max_bitpool);
                self.avdtp_cmd(AVDT_SETCONFIG, &[self.acp_seid << 2, INT_SEID << 2, AVDT_CAT_TRANS, 0, AVDT_CAT_CODEC, 6, 0, 0,
                    SBC_FREQ_44 | SBC_CH_STEREO, SBC_BLOCKS_16 | SBC_SUBBANDS_8 | SBC_ALLOC_LOUDNESS, 2, bitpool]);
            }
            AVDT_SETCONFIG => { self.av = Av::Opening; self.avdtp_cmd(AVDT_OPEN, &[self.acp_seid << 2]); }
            AVDT_OPEN => {
                // the media transport channel: a second L2CAP channel on the AVDTP PSM
                self.av = Av::MediaChannel;
                self.connect(PSM_AVDTP);
            }
            AVDT_START => {
                self.av = Av::Streaming;
                self.log.push("a2dp: streaming".into());
            }
            AVDT_SUSPEND => { self.av = Av::Open; self.media = None; self.log.push("a2dp: suspended".into()); }
            AVDT_CLOSE => self.av = Av::Idle,
            _ => {}
        }
    }

    /// Media due by `now_us`: SBC frames of the tone, packed into RTP packets (RFC 3550 header,
    /// payload type 96, timestamps in samples; A2DP's SBC media payload header with the frame
    /// count) as many as fit an L2CAP payload of one DH5 packet, while the link keeps up.
    pub fn step(&mut self, now_us: u64, backlog: usize) -> Vec<Vec<u8>> {
        self.now_us = now_us;
        self.kick(now_us);
        if self.av == Av::Streaming {
            let media_cid = self.chans.iter().filter(|c| c.psm == PSM_AVDTP && c.open()).nth(1).map(|c| c.rcid);
            if let (Some(cid), Some(m)) = (media_cid, self.media.as_mut()) {
                let spf = m.enc.samples_per_frame() as u64;
                let elapsed = now_us.saturating_sub(m.start_us);
                let due = elapsed * 44_100 / 1_000_000 / spf + 1;
                let per_packet = ((339 - 4 - 13) / m.enc.frame_len()).clamp(1, 15) as u64;
                // a phone keeps up to half a second ahead of the sink at most; if it fell behind
                // by more than that, it skips (an underrun the sink hears)
                if due > m.frames + 22_050 / spf { m.frames = due - 1; }
                let mut packets = Vec::new();
                while m.frames + per_packet <= due + 4 && backlog + packets.len() < 4 {
                    let mut payload = vec![0x80, 0x60];
                    payload.extend_from_slice(&m.seq.to_be_bytes());
                    payload.extend_from_slice(&((m.frames * spf) as u32).to_be_bytes());
                    payload.extend_from_slice(&1u32.to_be_bytes());
                    payload.push(per_packet as u8);
                    for _ in 0..per_packet {
                        let n = spf as usize;
                        let step = 2.0 * std::f64::consts::PI * m.hz / 44_100.0;
                        let mut pcm = Vec::with_capacity(2 * n);
                        for _ in 0..n {
                            let s = (m.phase.sin() * 16_000.0) as i16;
                            pcm.extend_from_slice(&[s, s]);
                            m.phase = (m.phase + step) % (2.0 * std::f64::consts::PI);
                        }
                        payload.extend_from_slice(&m.enc.encode(&pcm));
                        m.frames += 1;
                    }
                    m.seq = m.seq.wrapping_add(1);
                    packets.push(payload);
                }
                let over = m.until_us > 0 && elapsed >= m.until_us;
                for p in packets { self.l2cap(cid, &p); self.media_packets += 1; }
                if over { self.commands.push_front("stop".into()); self.kick(now_us); }
            }
        }
        std::mem::take(&mut self.out)
    }

    // ---------------------------------------------------------------- AVRCP
    /// The AVRCP target: every AV/C command is answered NOT IMPLEMENTED (AVCTP header with C/R
    /// set, the AV/C frame with response 0x08).
    fn avctp_rx(&mut self, c: &Chan, p: &[u8]) {
        if p.len() < 4 || p[0] & 2 != 0 { return; }
        let mut r = p.to_vec();
        r[0] |= 2;
        r[3] = 0x08;
        if self.debug { self.log.push(format!("avrcp: command type 0x{:02x} opcode 0x{:02x}: not implemented", p[3], p.get(5).copied().unwrap_or(0))); }
        self.avrcp_commands += 1;
        self.l2cap(c.rcid, &r);
    }
}

/// A data element sequence (Vol 3 Part B 3.2: type 6, size index 5 or 6) around `body`.
fn des(body: &[u8]) -> Vec<u8> {
    let mut v = if body.len() < 256 { vec![0x35, body.len() as u8] } else { let mut v = vec![0x36]; v.extend_from_slice(&(body.len() as u16).to_be_bytes()); v };
    v.extend_from_slice(body);
    v
}
fn uuid16(u: u16) -> Vec<u8> { vec![0x19, (u >> 8) as u8, u as u8] }
fn uint16(v: u16) -> Vec<u8> { vec![0x09, (v >> 8) as u8, v as u8] }
fn attr(id: u16, value: Vec<u8>) -> Vec<u8> { let mut a = uint16(id); a.extend(value); a }
/// The 16-bit UUIDs of a request's ServiceSearchPattern (the first data element sequence).
fn sdp_pattern(params: &[u8]) -> Vec<u16> {
    let (len, at) = match params.first() { Some(0x35) => (params.get(1).copied().unwrap_or(0) as usize, 2), Some(0x36) => (params.get(1..3).map_or(0, |b| u16::from_be_bytes([b[0], b[1]]) as usize), 3), _ => return Vec::new() };
    params.get(at..at + len).unwrap_or(&[]).windows(3).step_by(1).filter(|w| w[0] == 0x19).map(|w| u16::from_be_bytes([w[1], w[2]])).collect()
}
/// The phone's service records: handle and the attribute list (a data element sequence of
/// attribute ID, value pairs). AVRCP 1.4 target (class 0x110C, AVCTP 1.4 on PSM 0x17, profile
/// 0x110E, category 1 player), A2DP 1.3 source (class 0x110A, AVDTP 1.3 on PSM 0x19, profile
/// 0x110D).
fn sdp_records() -> Vec<(u32, Vec<u8>)> {
    let proto = |psm: u16, uuid: u16, version: u16| des(&[des(&[uuid16(0x0100), uint16(psm)].concat()), des(&[uuid16(uuid), uint16(version)].concat())].concat());
    let avrcp = [attr(0x0000, vec![0x0a, 0, 1, 0, 1]), attr(0x0001, des(&uuid16(0x110c))), attr(0x0004, proto(PSM_AVCTP, 0x0017, 0x0104)),
        attr(0x0009, des(&des(&[uuid16(0x110e), uint16(0x0104)].concat()))), attr(0x0311, uint16(0x0001))].concat();
    let a2dp = [attr(0x0000, vec![0x0a, 0, 1, 0, 2]), attr(0x0001, des(&uuid16(0x110a))), attr(0x0004, proto(PSM_AVDTP, 0x0019, 0x0103)),
        attr(0x0009, des(&des(&[uuid16(0x110d), uint16(0x0103)].concat())))].concat();
    vec![(0x0001_0001, des(&avrcp)), (0x0001_0002, des(&a2dp))]
}

/// RFCOMM's FCS: CRC-8 with the reversed polynomial 0xE0, initial 0xFF, ones' complement
/// (`rfc_calc_fcs` and `rfc_crctable`, stack/rfcomm/rfc_utils.c).
fn fcs(bytes: &[u8]) -> u8 {
    let mut c = 0xffu8;
    for &b in bytes {
        let mut x = c ^ b;
        for _ in 0..8 { x = if x & 1 != 0 { x >> 1 ^ 0xe0 } else { x >> 1 }; }
        c = x;
    }
    0xff - c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfcomm_fcs_matches_bluedroid_table() {
        // rfc_crctable[1] = 0x91: one byte 0xFE from the initial 0xFF
        assert_eq!(fcs(&[0xfe]), 0xff - 0x91);
        // SABM on DLCI 0 from the initiator: address 0x03, control 0x3F, length 0x01 -> 0x1C (TS 07.10 example)
        assert_eq!(fcs(&[0x03, 0x3f, 0x01]), 0x1c);
    }

    #[test]
    fn l2cap_connection_and_configuration() {
        let mut h = Host::new(false);
        h.started = true;
        h.connect(PSM_SDP);
        let req = std::mem::take(&mut h.out).remove(0);
        assert_eq!(&req[4..6], &[CONN_REQ, 1]);
        assert_eq!(&req[8..12], &[1, 0, 0x40, 0]);
        // the device answers with its CID 0x0041, success
        let out = h.l2cap_rx(&[12, 0, 1, 0, CONN_RSP, 1, 8, 0, 0x41, 0, 0x40, 0, 0, 0, 0, 0]);
        assert_eq!(out[0][4], CONFIG_REQ);
        assert_eq!(&out[0][8..10], &[0x41, 0]);
    }
}
