//! A minimal virtual network behind the virtual access point: DHCP, ARP and ICMP echo, enough for
//! firmware to get an IP address and see the link as usable. Frames in and out are Ethernet II.
//!
//! Default layout (QEMU's user-mode numbering, so it looks familiar):
//!   10.0.2.2  gateway / DHCP server  (MAC 02:53:49:4d:00:02)
//!   10.0.2.3  DNS
//!   10.0.2.15 the station
//! Traffic to the world's servers goes to `endpoint`, other traffic to the outside through the
//! NAT to the host (`nat`) when there is one, and TCP is refused otherwise (docs/world/network.md).

pub mod boundary;
pub mod endpoint;
pub mod nat;
pub mod stack;
pub mod tcp;
pub(crate) mod packet;
use crate::capture::{self, Direction};
use packet::{checksum, ethernet, ip_packet, transport_checksum, udp_packet, GATEWAY_MAC};

#[derive(emu_snap::Snap)]
pub struct VirtualNet {
    pub gw_mac: [u8; 6],
    pub gw_ip: [u8; 4],
    pub dns_ip: [u8; 4],
    pub sta_ip: [u8; 4],
    pub mask: [u8; 4],
    pub log: bool,
    /// the epoch NTP answers from (with emulated time)
    pub clock: crate::Clock,
    /// user-mode NAT to the host's network; None keeps everything inside the emulated subnet
    pub nat: Option<nat::Nat>,
    /// the world's own servers at 10.0.2.100-104 (`endpoint`), with or without the NAT
    pub endpoints: nat::Nat,
    /// a captive portal is in front of the network (`net captive on`): every name resolves to the
    /// portal at 10.0.2.104, which answers HTTP with a redirect until a POST, and other traffic
    /// to the outside is refused; a POST to it lets the station through
    pub captive: bool,
    pub dhcp_acks: u64,
    pub dns_answers: u64,
    pub ntp_answers: u64,
    pub tcp_rejects: u64,
    pub arp_replies: u64,
    pub pings: u64,
    pub unhandled: u64,
    /// packets of the station's dropped for a wrong IP, TCP, UDP or ICMP checksum
    pub bad_checksums: u64,
    /// datagrams of the station's whose fragments are not all here yet
    fragments: Vec<Fragments>,
    now_us: u64,
    /// the station's MAC, from its first frame: where the network's own pings go
    sta_mac: Option<[u8; 6]>,
    /// `net ping every MS`: the gateway pings the station, to measure downlink latency
    pub pinger: Option<Pinger>,
}

/// The gateway's pings to the station: when each went, and the round trips of the answers.
#[derive(Clone, Debug, Default, emu_snap::Snap)]
pub struct Pinger {
    pub interval_us: u64,
    next_us: u64,
    seq: u16,
    sent: std::collections::BTreeMap<u16, u64>,
    pub rtts_us: Vec<u64>,
}

impl Pinger {
    pub fn new(interval_us: u64, now_us: u64) -> Self { Pinger { interval_us, next_us: now_us, ..Default::default() } }
    /// "N sent, M answered, RTT min/median/max ms".
    pub fn summary(&self) -> String {
        let mut r = self.rtts_us.clone(); r.sort();
        let ms = |v: u64| v as f64 / 1000.0;
        if r.is_empty() { return format!("{} pings sent, none answered", self.seq); }
        format!("{} pings sent, {} answered, round trip min {:.1} median {:.1} mean {:.1} max {:.1} ms", self.seq, r.len(), ms(r[0]), ms(r[r.len() / 2]),
                ms(r.iter().sum::<u64>() / r.len() as u64), ms(r[r.len() - 1]))
    }
}

/// The fragments of one datagram (RFC 791 3.2): its addresses, protocol and identification, when the
/// first came, its length once the last is here, and the parts by offset.
#[derive(Clone, Debug, emu_snap::Snap)]
struct Fragments { key: [u8; 11], since_us: u64, length: Option<usize>, parts: std::collections::BTreeMap<usize, Vec<u8>> }

/// A datagram's missing fragments are waited for as long as Linux does (`IP_FRAG_TIME`), and this
/// many datagrams at once.
const FRAGMENT_TIMEOUT_US: u64 = 30_000_000;
const MAX_FRAGMENTED: usize = 4;

/// An address nothing on a network answers to: this host, loopback, multicast, reserved and
/// broadcast (RFC 6890). The NAT forwards nothing there: it would reach the host itself, or
/// every device around it.
fn unroutable(ip: &[u8; 4]) -> bool { matches!(ip[0], 0 | 127 | 224..=255) }

/// The identifier of the gateway's pings.
const PING_ID: u16 = 0x4d35;

fn be16(b: &[u8]) -> u16 { u16::from_be_bytes([b[0], b[1]]) }
fn ntp_fraction(nanos: u32) -> u32 {
    (((nanos as u64) << 32) / 1_000_000_000) as u32
}

impl VirtualNet {
    pub fn new(log: bool) -> Self {
        VirtualNet { gw_mac: GATEWAY_MAC, gw_ip: [10, 0, 2, 2], dns_ip: [10, 0, 2, 3],
                     sta_ip: [10, 0, 2, 15], mask: [255, 255, 255, 0],
                     log, clock: crate::Clock::default(), nat: None, endpoints: nat::Nat::endpoints(log), captive: false, dhcp_acks: 0, dns_answers: 0, ntp_answers: 0, tcp_rejects: 0, arp_replies: 0, pings: 0, unhandled: 0, bad_checksums: 0, fragments: Vec::new(), now_us: 0, sta_mac: None, pinger: None }
    }

    /// Handle one Ethernet frame from the station; returns frames to send back to it.
    pub fn handle(&mut self, eth: &[u8], now_us: u64) -> Vec<Vec<u8>> {
        if eth.len() < 14 { return Vec::new(); }
        if capture::on() { capture::ethernet(now_us, Direction::FromDevice, eth); }
        let out = self.answer(eth, now_us);
        if capture::on() { for f in &out { capture::ethernet(now_us, Direction::ToDevice, f); } }
        out
    }
    fn answer(&mut self, eth: &[u8], now_us: u64) -> Vec<Vec<u8>> {
        self.now_us = now_us;
        let mut src = [0u8; 6]; src.copy_from_slice(&eth[6..12]);
        if src[0] & 1 == 0 { self.sta_mac = Some(src); }
        match be16(&eth[12..14]) {
            0x0806 => self.arp(&eth[14..], &src),
            0x0800 => self.ipv4(&eth[14..], &src),
            et => { self.unhandled += 1; if self.log { eprintln!("[net] ignoring ethertype {:#06x} ({} bytes)", et, eth.len()); } Vec::new() }
        }
    }

    fn frame(&self, dst: &[u8; 6], ethertype: u16, payload: &[u8]) -> Vec<u8> {
        ethernet(dst, &self.gw_mac, ethertype, payload)
    }

    fn arp(&mut self, p: &[u8], src: &[u8; 6]) -> Vec<Vec<u8>> {
        if p.len() < 28 || be16(&p[6..8]) != 1 { return Vec::new(); }          // only requests
        let (sender, target) = (&p[14..18], &p[24..28]);
        if target == self.sta_ip || target == sender { return Vec::new(); }      // not ours to answer; an announcement
        // a probe asks whether an address is taken (RFC 5227): only the network's own are. A
        // request to talk to any other gets the gateway, which routes there
        let ours = target[..3] == self.gw_ip[..3] && (target == self.gw_ip || target == self.dns_ip || endpoint::is_endpoint(target.try_into().unwrap()));
        if sender == [0; 4] && !ours { return Vec::new(); }
        let mut r = Vec::with_capacity(28);
        r.extend_from_slice(&[0, 1, 8, 0, 6, 4, 0, 2]);                          // ethernet/ipv4, reply
        r.extend_from_slice(&self.gw_mac); r.extend_from_slice(target);           // sender = the address asked for
        r.extend_from_slice(src); r.extend_from_slice(&p[14..18]);                // target = the station
        self.arp_replies += 1;
        if self.log { eprintln!("[net] ARP who-has {}.{}.{}.{} -> {}", target[0], target[1], target[2], target[3], crate::wifi::mac_str(&self.gw_mac)); }
        vec![self.frame(src, 0x0806, &r)]
    }

    fn invalid_ipv4(&mut self) -> Vec<Vec<u8>> {
        self.unhandled += 1;
        if self.log { eprintln!("[net] ignoring a malformed IPv4 packet"); }
        Vec::new()
    }

    fn ipv4(&mut self, p: &[u8], src: &[u8; 6]) -> Vec<Vec<u8>> {
        if p.len() < 20 { return self.invalid_ipv4(); }
        let ihl = ((p[0] & 0xf) as usize) * 4;
        if p[0] >> 4 != 4 || ihl < 20 || p.len() < ihl { return self.invalid_ipv4(); }
        // Trust the header's total length: the frame may carry padding or a trailing FCS.
        let total = u16::from_be_bytes([p[2], p[3]]) as usize;
        if total < ihl || total > p.len() { return self.invalid_ipv4(); }
        if checksum(&p[..ihl], 0) != 0 { return self.bad_checksum("IP header"); }
        let whole;
        let (proto, mut body) = if be16(&p[6..8]) & 0x3fff == 0 { (p[9], &p[ihl..total]) } else {
            match self.reassemble(p, ihl, total) { Some(b) => { whole = b; (p[9], &whole[..]) } None => return Vec::new() }
        };
        if proto == 17 {
            if body.len() < 8 { return self.invalid_ipv4(); }
            let len = be16(&body[4..6]) as usize;
            if len < 8 || len > body.len() { return self.invalid_ipv4(); }
            body = &body[..len];
        }
        let mut sip = [0u8; 4]; sip.copy_from_slice(&p[12..16]);
        let mut dip = [0u8; 4]; dip.copy_from_slice(&p[16..20]);
        // a UDP checksum of 0 is none (RFC 768)
        let bad = match proto { 6 => transport_checksum(&sip, &dip, 6, body) != 0, 17 => be16(&body[6..8]) != 0 && transport_checksum(&sip, &dip, 17, body) != 0, 1 => checksum(body, 0) != 0, _ => false };
        if bad { return self.bad_checksum(match proto { 6 => "TCP", 17 => "UDP", _ => "ICMP" }); }
        let local = dip[..3] == self.gw_ip[..3];
        if self.captive && self.endpoints.portal_passed() { self.captive = false; if self.log { eprintln!("[net] captive portal: the station is through"); } }
        if self.captive {
            // names resolve to the portal
            if proto == 17 && body.len() >= 8 && be16(&body[2..4]) == 53 { return self.dns_to(&body[8..], src, &sip, &dip, be16(&body[0..2]), endpoint::PORTAL); }
            // anything else to the outside is refused while the portal holds the station
            if dip[..3] != self.gw_ip[..3] && dip != [255; 4] {
                match proto {
                    6 => return self.tcp_reject(body, src, &sip, &dip),
                    17 => return Vec::new(),
                    _ => {}
                }
            }
        }
        match proto {
            17 if body.len() >= 8 && endpoint::is_endpoint(&dip) => {
                let (sport, dport, now) = (be16(&body[0..2]), be16(&body[2..4]), self.now_us);
                self.endpoints.udp_out(src, &sip, sport, &dip, &dip, dport, &body[8..], now);
                Vec::new()
            }
            6 if endpoint::is_endpoint(&dip) => { let now = self.now_us; self.endpoints.tcp_in(src, &sip, &dip, body, now) }
            17 if body.len() >= 8 && be16(&body[2..4]) == 67 => self.dhcp(&body[8..], src),
            // with NAT the flow goes out through a host socket; DNS is redirected to the host's own
            // resolver but still looks like it came from the emulated one
            17 if body.len() >= 8 && self.nat.is_some() && (be16(&body[2..4]) == 53 || !local && !unroutable(&dip)) => {
                let (sport, dport) = (be16(&body[0..2]), be16(&body[2..4]));
                let (host_dst, reply_src) = if dport == 53 { (self.nat.as_ref().unwrap().resolver, dip) } else { (dip, dip) };
                let now = self.now_us;
                self.nat.as_mut().unwrap().udp_out(src, &sip, sport, &host_dst, &reply_src, dport, &body[8..], now);
                Vec::new()
            }
            6 if self.nat.is_some() && !local && !unroutable(&dip) => {
                let now = self.now_us;
                self.nat.as_mut().unwrap().tcp_in(src, &sip, &dip, body, now)
            }
            17 if body.len() >= 8 && be16(&body[2..4]) == 53 => self.dns(&body[8..], src, &sip, &dip, be16(&body[0..2])),
            17 if body.len() >= 8 && be16(&body[2..4]) == 123 => self.ntp(&body[8..], src, &sip, &dip, be16(&body[0..2])),
            6 => self.tcp_reject(body, src, &sip, &dip),
            1 if body.len() >= 8 && body[0] == 0 && dip == self.gw_ip && be16(&body[4..6]) == PING_ID => {   // an answer to the gateway's ping
                let seq = be16(&body[6..8]);
                let now = self.now_us;
                if let Some(p) = &mut self.pinger {
                    if let Some(t) = p.sent.remove(&seq) {
                        p.rtts_us.push(now - t);
                        if self.log { eprintln!("[net] ping {seq}: {:.1} ms", (now - t) as f64 / 1000.0); }
                    }
                }
                Vec::new()
            }
            1 if body.len() >= 8 && body[0] == 8 => {                              // ICMP echo request
                let mut icmp = body.to_vec(); icmp[0] = 0; icmp[2] = 0; icmp[3] = 0;
                let c = checksum(&icmp, 0).to_be_bytes(); icmp[2] = c[0]; icmp[3] = c[1];
                self.pings += 1;
                let mut dst_ip = [0u8; 4]; dst_ip.copy_from_slice(&p[12..16]);
                let mut src_ip = [0u8; 4]; src_ip.copy_from_slice(&p[16..20]);
                if self.log { eprintln!("[net] ICMP echo request -> reply ({} bytes)", icmp.len()); }
                vec![self.frame(src, 0x0800, &ip_packet(1, &src_ip, &dst_ip, &icmp))]
            }
            _ => { self.unhandled += 1; if self.log { eprintln!("[net] ignoring IPv4 proto {} ({} bytes)", proto, p.len()); } Vec::new() }
        }
    }

    /// BOOTP/DHCP: answer DISCOVER with OFFER and REQUEST with ACK.
    fn dhcp(&mut self, d: &[u8], src: &[u8; 6]) -> Vec<Vec<u8>> {
        if d.len() < 240 || d[0] != 1 || d[236..240] != [0x63, 0x82, 0x53, 0x63] { return Vec::new(); }
        let (mut msg_type, mut asked, mut server) = (0u8, None, None);
        let mut i = 240;
        while i + 1 < d.len() {
            let (opt, len) = (d[i], d[i + 1] as usize);
            if opt == 255 { break; }
            if opt == 0 { i += 1; continue; }
            if i + 2 + len > d.len() { break; }
            let address = || <[u8; 4]>::try_from(&d[i + 2..i + 2 + len]).ok();
            match opt { 53 if len == 1 => msg_type = d[i + 2], 50 => asked = address(), 54 => server = address(), _ => {} }
            i += 2 + len;
        }
        // DISCOVER->OFFER, REQUEST->ACK, or NAK for an address this server does not give (a lease
        // remembered from another network, RFC 2131 4.3.2); INFORM->ACK without an address
        if msg_type == 3 && server.is_some_and(|s| s != self.gw_ip) { return Vec::new(); }
        let ciaddr: [u8; 4] = d[12..16].try_into().unwrap();
        let wants = asked.or((ciaddr != [0; 4]).then_some(ciaddr));
        let reply_type = match msg_type { 1 => 2, 3 if wants.is_some_and(|a| a != self.sta_ip) => 6, 3 | 8 => 5, _ => return Vec::new() };

        let mut b = vec![0u8; 240];
        b[0] = 2; b[1] = 1; b[2] = 6;                                   // BOOTREPLY, ethernet, 6-byte MAC
        b[4..8].copy_from_slice(&d[4..8]);                              // xid
        b[10..12].copy_from_slice(&d[10..12]);                          // flags
        if msg_type != 8 && reply_type != 6 { b[16..20].copy_from_slice(&self.sta_ip); }   // yiaddr
        if msg_type == 3 && reply_type == 5 { b[12..16].copy_from_slice(&ciaddr); }
        b[20..24].copy_from_slice(&self.gw_ip);                         // siaddr
        b[28..34].copy_from_slice(src);                                 // chaddr
        b[236..240].copy_from_slice(&[0x63, 0x82, 0x53, 0x63]);
        b.extend_from_slice(&[53, 1, reply_type]);
        b.extend_from_slice(&[54, 4]); b.extend_from_slice(&self.gw_ip);         // server id
        if reply_type != 6 {
            if msg_type != 8 { b.extend_from_slice(&[51, 4, 0, 1, 0x51, 0x80]); }                 // lease 86400 s
            b.extend_from_slice(&[1, 4]); b.extend_from_slice(&self.mask);
            b.extend_from_slice(&[3, 4]); b.extend_from_slice(&self.gw_ip);           // router
            b.extend_from_slice(&[6, 4]); b.extend_from_slice(&self.dns_ip);          // DNS
        }
        b.push(255);
        while b.len() < 300 { b.push(0); }

        let mut udp = Vec::with_capacity(8 + b.len());
        udp.extend_from_slice(&67u16.to_be_bytes()); udp.extend_from_slice(&68u16.to_be_bytes());
        udp.extend_from_slice(&((8 + b.len()) as u16).to_be_bytes()); udp.extend_from_slice(&[0, 0]);   // checksum optional in IPv4
        udp.extend_from_slice(&b);

        if reply_type == 5 { self.dhcp_acks += 1; }
        if self.log { eprintln!("[net] DHCP {} -> {} for {}.{}.{}.{}", match msg_type { 1 => "DISCOVER", 3 => "REQUEST", _ => "INFORM" },
                                match reply_type { 2 => "OFFER", 5 => "ACK", _ => "NAK" },
                                self.sta_ip[0], self.sta_ip[1], self.sta_ip[2], self.sta_ip[3]); }
        // Unicast the reply unless the client asked for a broadcast one (BOOTP flags bit 15): a
        // unicast frame travels under the pairwise key, which keeps the group key out of the picture.
        let want_bcast = d[10] & 0x80 != 0 || reply_type == 6;
        let (l2, l3) = if want_bcast { ([0xffu8; 6], [255u8, 255, 255, 255]) } else { (*src, self.sta_ip) };
        let ip = ip_packet(17, &self.gw_ip, &l3, &udp);
        vec![self.frame(&l2, 0x0800, &ip)]
    }
}

impl VirtualNet {
    /// Pump the NAT's host sockets; returns frames for the guest.
    pub fn poll(&mut self, now_us: u64) -> Vec<Vec<u8>> {
        self.now_us = now_us;
        let mut out = self.endpoints.poll(now_us);
        if let Some(n) = &mut self.nat { out.extend(n.poll(now_us)); }
        if let (Some(p), Some(mac)) = (&mut self.pinger, self.sta_mac) {
            if now_us >= p.next_us && self.dhcp_acks > 0 {
                p.next_us = now_us + p.interval_us;
                p.seq = p.seq.wrapping_add(1);
                p.sent.insert(p.seq, now_us);
                if p.sent.len() > 64 { let first = *p.sent.keys().next().unwrap(); p.sent.remove(&first); }
                // ICMP echo request, 32 bytes of data, as ping sends by default (56) is not needed
                let mut icmp = vec![8, 0, 0, 0];
                icmp.extend_from_slice(&PING_ID.to_be_bytes());
                icmp.extend_from_slice(&p.seq.to_be_bytes());
                icmp.extend((0..32u8).map(|i| b'a' + i % 26));
                let c = checksum(&icmp, 0).to_be_bytes(); icmp[2] = c[0]; icmp[3] = c[1];
                out.push(ethernet(&mac, &self.gw_mac, 0x0800, &ip_packet(1, &self.gw_ip, &self.sta_ip, &icmp)));
            }
        }
        if capture::on() { for f in &out { capture::ethernet(now_us, Direction::ToDevice, f); } }
        out
    }
    /// When the next ping goes, if pinging.
    pub fn next_ping_us(&self) -> Option<u64> { self.pinger.as_ref().filter(|_| self.sta_mac.is_some() && self.dhcp_acks > 0).map(|p| p.next_us) }

    /// Answer A queries with the local resolver address, so name lookups resolve to something that
    /// exists in the emulated network (NTP in particular). AAAA is answered empty so IPv6 is skipped.
    fn dns(&mut self, q: &[u8], src: &[u8; 6], sip: &[u8; 4], dip: &[u8; 4], sport: u16) -> Vec<Vec<u8>> {
        let answer = self.dns_ip;
        self.dns_to(q, src, sip, dip, sport, answer)
    }

    /// Answer an A query with `answer` (and AAAA with nothing).
    fn dns_to(&mut self, q: &[u8], src: &[u8; 6], sip: &[u8; 4], dip: &[u8; 4], sport: u16, answer: [u8; 4]) -> Vec<Vec<u8>> {
        if q.len() < 12 || be16(&q[2..4]) & 0x8000 != 0 { return Vec::new(); }
        let mut i = 12;
        let mut name = String::new();
        while i < q.len() && q[i] != 0 {
            let l = q[i] as usize;
            if l > 63 || i + 1 + l > q.len() { return Vec::new(); }
            if !name.is_empty() { name.push('.'); }
            name.push_str(&String::from_utf8_lossy(&q[i + 1..i + 1 + l]));
            i += 1 + l;
        }
        if i + 5 > q.len() { return Vec::new(); }
        let qtype = be16(&q[i + 1..i + 3]);
        let qend = i + 5;
        let mut r = Vec::with_capacity(qend + 16);
        r.extend_from_slice(&q[0..2]);                                  // transaction id
        r.extend_from_slice(&[0x81, 0x80, 0, 1]);                        // response, recursion available
        r.extend_from_slice(&(if qtype == 1 { 1u16 } else { 0 }).to_be_bytes());   // answer count
        r.extend_from_slice(&[0, 0, 0, 0]);
        r.extend_from_slice(&q[12..qend]);
        if qtype == 1 {
            r.extend_from_slice(&[0xc0, 0x0c, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4]);      // A, TTL 60
            r.extend_from_slice(&answer);
        }
        self.dns_answers += 1;
        if self.log { eprintln!("[net] DNS {} {} -> {}", name, if qtype == 1 { "A" } else { "AAAA" },
                                if qtype == 1 { format!("{}.{}.{}.{}", answer[0], answer[1], answer[2], answer[3]) } else { "(none)".into() }); }
        let udp = udp_packet(dip, sip, 53, sport, &r);
        vec![self.frame(src, 0x0800, &ip_packet(17, dip, sip, &udp))]
    }

    /// SNTP: hand out the world's time (its epoch plus emulated time), so firmware waiting for
    /// time gets it. The host's clock is not read: it enters only as the epoch.
    #[allow(clippy::identity_op, reason = "the zero leap-indicator field remains visible in the packed header")]
    fn ntp(&mut self, q: &[u8], src: &[u8; 6], sip: &[u8; 4], dip: &[u8; 4], sport: u16) -> Vec<Vec<u8>> {
        if q.len() < 48 { return Vec::new(); }
        let (unix, nanos) = self.clock.unix_time(self.now_us);
        let secs = (unix + 2_208_988_800) as u32;                        // seconds since 1900
        let frac = ntp_fraction(nanos);
        let mut r = vec![0u8; 48];
        r[0] = (0 << 6) | (4 << 3) | 4;                                  // no warning, version 4, server
        r[1] = 1;                                                        // stratum 1
        r[2] = q[2]; r[3] = 0xec;                                        // poll, precision
        r[12..16].copy_from_slice(b"LOCL");
        for off in [16usize, 32, 40] {                                   // reference, receive, transmit
            r[off..off + 4].copy_from_slice(&secs.to_be_bytes());
            r[off + 4..off + 8].copy_from_slice(&frac.to_be_bytes());
        }
        r[24..32].copy_from_slice(&q[40..48]);                           // originate = client transmit
        self.ntp_answers += 1;
        if self.log { eprintln!("[net] NTP request -> world time ({} s since 1900)", secs); }
        let udp = udp_packet(dip, sip, 123, sport, &r);
        vec![self.frame(src, 0x0800, &ip_packet(17, dip, sip, &udp))]
    }

    /// Nothing listens there: a reset, so that firmware does not sit in a long connect timeout.
    fn tcp_reject(&mut self, t: &[u8], src: &[u8; 6], sip: &[u8; 4], dip: &[u8; 4]) -> Vec<Vec<u8>> {
        let Some(s) = tcp::Segment::parse(t) else { return self.invalid_ipv4() };
        if s.flags & (tcp::SYN | tcp::ACK) == tcp::SYN {
            self.tcp_rejects += 1;
            if self.log { eprintln!("[net] TCP {}.{}.{}.{}:{} -> refused", dip[0], dip[1], dip[2], dip[3], s.dport); }
        }
        tcp::Ends { guest_mac: *src, guest_ip: *sip, guest_port: s.sport, dst_ip: *dip, dst_port: s.dport }.refuse(&s).into_iter().collect()
    }

    fn bad_checksum(&mut self, what: &str) -> Vec<Vec<u8>> {
        self.bad_checksums += 1;
        if self.log { eprintln!("[net] dropping a packet with a wrong {what} checksum"); }
        Vec::new()
    }

    /// Take a fragment in (RFC 791 3.2): the datagram's text once all of it is here.
    fn reassemble(&mut self, p: &[u8], ihl: usize, total: usize) -> Option<Vec<u8>> {
        let now = self.now_us;
        self.fragments.retain(|f| now.saturating_sub(f.since_us) < FRAGMENT_TIMEOUT_US);
        let mut key = [0u8; 11];
        key[..8].copy_from_slice(&p[12..20]); key[8] = p[9]; key[9..].copy_from_slice(&p[4..6]);
        let (at, more, part) = ((be16(&p[6..8]) & 0x1fff) as usize * 8, p[6] & 0x20 != 0, &p[ihl..total]);
        if part.is_empty() || more && part.len() % 8 != 0 || at + part.len() > 65_535 - ihl { self.unhandled += 1; return None; }
        let i = self.fragments.iter().position(|f| f.key == key).unwrap_or_else(|| {
            if self.fragments.len() >= MAX_FRAGMENTED { self.fragments.remove(0); }
            self.fragments.push(Fragments { key, since_us: now, length: None, parts: Default::default() });
            self.fragments.len() - 1
        });
        let f = &mut self.fragments[i];
        if !more { f.length = Some(at + part.len()); }
        f.parts.insert(at, part.to_vec());
        let length = f.length?;
        let mut whole = Vec::with_capacity(length);
        for (&at, part) in &f.parts {
            if at > whole.len() { return None; }                                  // a hole
            if at + part.len() > whole.len() { whole.truncate(at); whole.extend_from_slice(part); }
        }
        if whole.len() < length { return None; }
        whole.truncate(length);
        self.fragments.remove(i);
        Some(whole)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ntp_fraction_converts_nanoseconds() {
        assert_eq!(ntp_fraction(500_000_000), 0x8000_0000);
        assert_eq!(ntp_fraction(250_000_000), 0x4000_0000);
    }

    #[test]
    fn malformed_ip_udp_and_icmp_are_rejected_before_dispatch() {
        let mut net = VirtualNet::new(false);
        net.nat = Some(nat::Nat::new(false));
        for proto in [1, 17] {
            for len in 0..8 {
                let mut body = vec![0; len];
                if proto == 1 && len > 0 { body[0] = 8; }
                let packet = ip_packet(proto, &net.sta_ip, &net.gw_ip, &body);
                assert!(net.ipv4(&packet, &[2; 6]).is_empty());
            }
        }
        let mut packet = ip_packet(1, &net.sta_ip, &net.gw_ip, &[8; 8]);
        for ihl in 0..5 {
            packet[0] = 0x40 | ihl;
            assert!(net.ipv4(&packet, &[2; 6]).is_empty());
        }
        assert_eq!(net.pings, 0);
        assert_eq!(net.unhandled + net.bad_checksums, 21);
    }

    #[test]
    fn ipv4_options_df_and_frame_padding_preserve_icmp_payload() {
        let mut net = VirtualNet::new(false);
        let mut request = [8, 0, 0, 0, 0x12, 0x34, 0, 1, 0x42];
        let check = checksum(&request, 0);
        request[2..4].copy_from_slice(&check.to_be_bytes());
        let mut packet = ip_packet(1, &net.sta_ip, &net.gw_ip, &request);
        packet.splice(20..20, [1, 1, 0, 0]); // Four bytes of IPv4 options.
        packet[0] = 0x46;
        packet[6] = 0x40; // DF does not require fragment reassembly.
        let total = packet.len() as u16;
        packet[2..4].copy_from_slice(&total.to_be_bytes());
        header_checksum(&mut packet, 24);
        packet.extend_from_slice(&[0; 12]); // Link-layer trailer is outside total_len.
        let reply = net.ipv4(&packet, &[2; 6]);
        assert_eq!(reply.len(), 1);
        assert_eq!(&reply[0][38..], &request[4..]);
        assert_eq!(net.unhandled, 0);
    }

    fn header_checksum(packet: &mut [u8], ihl: usize) {
        packet[10..12].fill(0);
        let check = checksum(&packet[..ihl], 0);
        packet[10..12].copy_from_slice(&check.to_be_bytes());
    }

    #[test]
    fn a_fragmented_datagram_is_put_together_in_any_order() {
        let mut net = VirtualNet::new(false);
        let mut echo = vec![8, 0, 0, 0, 0x12, 0x34, 0, 1];
        echo.extend((0..4000u32).map(|i| i as u8));
        let check = checksum(&echo, 0);
        echo[2..4].copy_from_slice(&check.to_be_bytes());
        let mut parts = packet::ip_packets(1, &net.sta_ip, &net.gw_ip, &echo, 7);
        assert_eq!(parts.len(), 3);
        parts.swap(0, 2);
        assert!(net.ipv4(&parts[0], &[2; 6]).is_empty());
        assert!(net.ipv4(&parts[1], &[2; 6]).is_empty());
        assert!(net.ipv4(&parts[1], &[2; 6]).is_empty(), "a part that comes twice");
        let reply = net.ipv4(&parts[2], &[2; 6]);
        assert_eq!(reply.len(), 1);
        assert_eq!(&reply[0][42..], &echo[8..]);
        assert!(net.fragments.is_empty());
        // parts that never become whole are bounded
        for id in 100..200 { let p = packet::ip_packets(1, &net.sta_ip, &net.gw_ip, &echo, id); net.ipv4(&p[0], &[2; 6]); }
        assert_eq!(net.fragments.len(), MAX_FRAGMENTED);
    }

    #[test]
    fn a_wrong_checksum_is_dropped() {
        let mut net = VirtualNet::new(false);
        let mut packet = ip_packet(17, &net.sta_ip, &net.gw_ip, &udp_packet(&net.sta_ip, &net.gw_ip, 1234, 123, &[0x23; 48]));
        assert_eq!(net.ipv4(&packet, &[2; 6]).len(), 1);
        packet[40] ^= 1;
        assert!(net.ipv4(&packet, &[2; 6]).is_empty());
        packet[8] ^= 1;
        assert!(net.ipv4(&packet, &[2; 6]).is_empty());
        assert_eq!(net.bad_checksums, 2);
    }

    #[test]
    fn the_nat_reaches_neither_the_host_nor_its_neighbours() {
        let mut net = VirtualNet::new(false);
        net.nat = Some(nat::Nat::new(false));
        for dst in [[127, 0, 0, 1], [0, 0, 0, 0], [224, 0, 0, 251], [255; 4], [10, 0, 2, 255]] {
            let packet = ip_packet(17, &net.sta_ip, &dst, &udp_packet(&net.sta_ip, &dst, 5353, 5353, b"x"));
            assert!(net.ipv4(&packet, &[2; 6]).is_empty());
        }
        assert_eq!(net.nat.as_ref().unwrap().udp_flows, 0);
        let mut syn = vec![0x04, 0xd2, 0, 22, 0, 0, 0, 9, 0, 0, 0, 0, 0x50, 2, 1, 0, 0, 0, 0, 0];
        let check = transport_checksum(&net.sta_ip, &[127, 0, 0, 1], 6, &syn);
        syn[16..18].copy_from_slice(&check.to_be_bytes());
        let reply = net.ipv4(&ip_packet(6, &net.sta_ip, &[127, 0, 0, 1], &syn), &[2; 6]);
        assert_eq!(reply[0][47], tcp::RST | tcp::ACK);
        assert_eq!(net.tcp_rejects, 1);
    }

    #[test]
    fn an_address_probe_is_answered_only_for_an_address_in_use() {
        let mut net = VirtualNet::new(false);
        let arp = |sender: [u8; 4], target: [u8; 4]| {
            let mut p = vec![0, 1, 8, 0, 6, 4, 0, 1, 2, 2, 2, 2, 2, 2];
            p.extend_from_slice(&sender); p.extend_from_slice(&[0; 6]); p.extend_from_slice(&target); p
        };
        assert_eq!(net.arp(&arp([10, 0, 2, 15], [10, 0, 2, 2]), &[2; 6]).len(), 1);
        assert_eq!(net.arp(&arp([10, 0, 2, 15], [192, 168, 1, 1]), &[2; 6]).len(), 1, "the gateway routes there");
        assert_eq!(net.arp(&arp([0; 4], [10, 0, 2, 2]), &[2; 6]).len(), 1, "taken");
        assert!(net.arp(&arp([0; 4], [10, 0, 2, 50]), &[2; 6]).is_empty(), "free: a station may take it (RFC 5227)");
        assert!(net.arp(&arp([10, 0, 2, 50], [10, 0, 2, 50]), &[2; 6]).is_empty(), "an announcement is no question");
    }

    #[test]
    fn a_lease_of_another_network_is_refused() {
        let mut net = VirtualNet::new(false);
        let request = |options: &[u8]| { let mut d = vec![0u8; 240]; d[0] = 1; d[236..240].copy_from_slice(&[0x63, 0x82, 0x53, 0x63]); d.extend_from_slice(options); d.push(255); d };
        let kind = |r: &[Vec<u8>]| r[0][14 + 20 + 8 + 242];
        assert_eq!(kind(&net.dhcp(&request(&[53, 1, 3, 50, 4, 192, 168, 1, 9]), &[2; 6])), 6, "NAK");
        assert_eq!(kind(&net.dhcp(&request(&[53, 1, 3, 50, 4, 10, 0, 2, 15]), &[2; 6])), 5, "ACK");
        assert!(net.dhcp(&request(&[53, 1, 3, 50, 4, 10, 0, 2, 15, 54, 4, 1, 1, 1, 1]), &[2; 6]).is_empty(), "another server's offer was taken");
        assert_eq!(net.dhcp_acks, 1);
    }

    #[test]
    fn udp_length_excludes_extra_ip_body_bytes() {
        let mut net = VirtualNet::new(false);
        let mut request = [0; 48]; request[0] = 0x23;
        let mut udp = udp_packet(&net.sta_ip, &net.gw_ip, 1234, 123, &request);
        udp.extend_from_slice(b"padding");
        let packet = ip_packet(17, &net.sta_ip, &net.gw_ip, &udp);
        let reply = net.ipv4(&packet, &[2; 6]);
        assert_eq!(reply.len(), 1);
        assert_eq!(reply[0].len(), 14 + 20 + 8 + 48);
        assert_eq!(net.ntp_answers, 1);
        assert_eq!(net.unhandled, 0);
    }

    #[test]
    fn icmp_reply_uses_shared_valid_packet_checksums() {
        let mut net = VirtualNet::new(false);
        let mut request = vec![8, 0, 0, 0, 0x12, 0x34, 0, 1, 0x42];
        let check = checksum(&request, 0);
        request[2..4].copy_from_slice(&check.to_be_bytes());
        let packet = ip_packet(1, &net.sta_ip, &net.gw_ip, &request);
        let reply = net.ipv4(&packet, &[2; 6]);
        assert_eq!(reply.len(), 1);
        assert_eq!(reply[0][34], 0);
        assert_eq!(checksum(&reply[0][14..34], 0), 0);
        assert_eq!(checksum(&reply[0][34..], 0), 0);
    }

    #[test]
    fn ntp_answers_the_world_epoch_plus_emulated_time_not_the_host_clock() {
        let mut net = VirtualNet::new(false);
        net.clock = crate::Clock::new(0, 1_765_200_000_500);
        let mut request = [0; 48]; request[0] = 0x23;
        let udp = udp_packet(&net.sta_ip, &net.gw_ip, 1234, 123, &request);
        let packet = ip_packet(17, &net.sta_ip, &net.gw_ip, &udp);
        net.now_us = 2_250_000;
        let reply = net.ipv4(&packet, &[2; 6]);
        let ntp = &reply[0][42..];
        let transmit = u32::from_be_bytes(ntp[40..44].try_into().unwrap());
        assert_eq!(transmit as u64, 1_765_200_002 + 2_208_988_800, "epoch 1765200000.5 s + 2.25 s");
        assert_eq!(u32::from_be_bytes(ntp[44..48].try_into().unwrap()), 0xc000_0000, "and 0.75 s");
    }
}
