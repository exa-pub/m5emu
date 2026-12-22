use super::*;
use crate::net::tcp::{FIN, PSH};
use std::net::TcpListener;

const GUEST: [u8; 4] = [10, 0, 2, 15];
const HOST: [u8; 4] = [127, 0, 0, 1];
const WINDOW: u16 = 65_535;

/// A segment from the guest's port 1234 to port 80.
fn segment(seq: u32, ack: u32, flags: u8, data: &[u8]) -> Vec<u8> {
    let mut seg = vec![0; 20];
    seg[..2].copy_from_slice(&1234u16.to_be_bytes());
    seg[2..4].copy_from_slice(&80u16.to_be_bytes());
    seg[4..8].copy_from_slice(&seq.to_be_bytes());
    seg[8..12].copy_from_slice(&ack.to_be_bytes());
    seg[12] = 0x50; seg[13] = flags;
    seg[14..16].copy_from_slice(&WINDOW.to_be_bytes());
    seg.extend_from_slice(data);
    seg
}
/// A flow that has seen the guest's SYN with sequence number 199.
fn flow(transport: Transport) -> Tcp {
    let syn = segment(199, 0, SYN, &[]);
    Tcp { id: 0, conn: Conn::new(Ends { guest_mac: [2; 6], guest_ip: GUEST, guest_port: 1234, dst_ip: HOST, dst_port: 80 }, 99, &Segment::parse(&syn).unwrap()),
          transport, host_shut: false, last_activity_us: 0 }
}
/// The same, past its handshake: the guest's next byte is 200, the relay's 100.
fn open_flow(transport: Transport) -> Tcp {
    let mut c = flow(transport);
    c.conn.syn_ack(0);
    c.conn.segment_in(&Segment::parse(&segment(200, 100, ACK, &[])).unwrap(), 0, &mut Vec::new());
    c
}
fn guest(nat: &mut Nat, seg: &[u8], now_us: u64) -> Vec<Vec<u8>> { nat.tcp_in(&[2; 6], &GUEST, &HOST, seg, now_us) }
/// (flags, seq, ack, payload) of a frame for the guest.
fn read(frame: &[u8]) -> (u8, u32, u32, &[u8]) {
    let t = &frame[34..];
    let hl = (t[12] >> 4) as usize * 4;
    (t[13], u32::from_be_bytes(t[4..8].try_into().unwrap()), u32::from_be_bytes(t[8..12].try_into().unwrap()), &t[hl..])
}

fn socket_pair() -> (TcpStream, TcpStream) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let a = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let b = listener.accept().unwrap().0;
    a.set_nonblocking(true).unwrap();
    b.set_read_timeout(Some(std::time::Duration::from_secs(1))).unwrap();
    (a, b)
}

// The relay is nonblocking; wait for kernel loopback delivery without advancing emulated time.
fn poll_ready(nat: &mut Nat, now_us: u64) -> Vec<Vec<u8>> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(1);
    loop {
        let frames = nat.poll(now_us);
        if !frames.is_empty() { return frames; }
        assert!(std::time::Instant::now() < deadline, "loopback delivery timed out");
        std::thread::yield_now();
    }
}

struct ShortWriter { bytes: Vec<u8>, allowance: usize }
impl Write for ShortWriter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.allowance == 0 { return Err(ErrorKind::WouldBlock.into()); }
        let n = bytes.len().min(self.allowance).min(2);
        self.bytes.extend_from_slice(&bytes[..n]); self.allowance -= n;
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> { Ok(()) }
}

#[test]
fn short_write_and_would_block_preserve_exact_remaining_bytes() {
    let mut writer = ShortWriter { bytes: Vec::new(), allowance: 3 };
    let mut queue = VecDeque::from(b"abcdefgh".to_vec());
    assert_eq!(flush_pending(&mut writer, &mut queue).unwrap(), 3);
    assert_eq!(queue.make_contiguous(), b"defgh");
    assert_eq!(flush_pending(&mut writer, &mut queue).unwrap(), 0);
    writer.allowance = 100;
    assert_eq!(flush_pending(&mut writer, &mut queue).unwrap(), 5);
    assert!(queue.is_empty());
    assert_eq!(writer.bytes, b"abcdefgh");
}

#[test]
fn connector_permits_are_bounded_until_the_worker_drops_them() {
    let counter = AtomicUsize::new(0);
    let mut permits: Vec<_> = (0..MAX_CONNECTS).map(|_| ConnectPermit::acquire(&counter).unwrap()).collect();
    assert!(ConnectPermit::acquire(&counter).is_none());
    permits.pop();
    assert!(ConnectPermit::acquire(&counter).is_some());
}

#[test]
fn udp_at_capacity_reuses_existing_flows_and_evicts_the_least_recent() {
    let receiver = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    receiver.set_read_timeout(Some(std::time::Duration::from_secs(1))).unwrap();
    let port = receiver.local_addr().unwrap().port();
    let mut nat = Nat::new(false);
    let mut bytes = [0; 16];
    for sport in 0..MAX_FLOWS as u16 {
        nat.udp_out(&[2; 6], &[10, 0, 2, 15], sport, &[127, 0, 0, 1], &[127, 0, 0, 1], port, b"one", sport as u64);
        assert_eq!(receiver.recv_from(&mut bytes).unwrap().0, 3);
    }
    nat.udp_out(&[2; 6], &[10, 0, 2, 15], 0, &[127, 0, 0, 1], &[127, 0, 0, 1], port, b"reuse", 100);
    assert_eq!(receiver.recv_from(&mut bytes).unwrap().0, 5);
    assert_eq!(nat.udp_flows, MAX_FLOWS as u64);
    nat.udp_out(&[2; 6], &[10, 0, 2, 15], 1234, &[127, 0, 0, 1], &[127, 0, 0, 1], port, b"new", 101);
    assert_eq!(receiver.recv_from(&mut bytes).unwrap().0, 3);
    assert_eq!(nat.udp.len(), MAX_FLOWS);
    assert_eq!(nat.udp_evicted, 1);
    assert!(nat.udp.iter().any(|f| f.guest_port == 0));
    assert!(!nat.udp.iter().any(|f| f.guest_port == 1));
    assert!(nat.udp.iter().any(|f| f.guest_port == 1234));
    assert_eq!(nat.udp_send_errors, 0);
}

#[test]
fn udp_ignores_other_senders_and_preserves_dns_reply_address() {
    let resolver = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    resolver.set_read_timeout(Some(std::time::Duration::from_secs(1))).unwrap();
    let intruder = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let mut nat = Nat::new(false);
    nat.udp_out(&[2; 6], &[10, 0, 2, 15], 1234, &[127, 0, 0, 1], &[10, 0, 2, 3], resolver.local_addr().unwrap().port(), b"query", 0);
    let mut bytes = [0; 32];
    let (_, from) = resolver.recv_from(&mut bytes).unwrap();
    intruder.send_to(b"forged", from).unwrap();
    resolver.send_to(b"answer", from).unwrap();
    let frames = poll_ready(&mut nat, 1);
    assert_eq!(frames.len(), 1);
    assert_eq!(&frames[0][26..30], &[10, 0, 2, 3]);
    assert_eq!(&frames[0][42..], b"answer");
}


#[test]
fn a_connection_carries_both_directions_and_both_ends() {
    let (socket, mut host) = socket_pair();
    let mut nat = Nat::new(false);
    nat.tcp.push(open_flow(Transport::Connected(Some(socket))));
    assert!(guest(&mut nat, &segment(200, 100, ACK | FIN, b"hello"), 0).is_empty(), "acknowledged with what comes back, or later");
    nat.poll(1);
    let mut received = Vec::new(); host.read_to_end(&mut received).unwrap();
    assert_eq!(received, b"hello", "the data, then the guest's end");
    host.write_all(b"bye").unwrap();
    assert_eq!(read(&poll_ready(&mut nat, 2)[0]), (PSH | ACK, 100, 206, &b"bye"[..]), "the other direction goes on");
    host.shutdown(std::net::Shutdown::Write).unwrap();
    assert_eq!(read(&poll_ready(&mut nat, 3)[0]), (FIN | ACK, 103, 206, &[][..]));
    guest(&mut nat, &segment(206, 104, ACK, &[]), 4);
    nat.poll(5);
    assert!(matches!(nat.tcp[0].transport, Transport::TimeWait), "the host's socket is released");
    assert_eq!(read(&guest(&mut nat, &segment(205, 104, ACK | FIN, &[]), 6)[0]).2, 206, "a FIN sent again is acknowledged again");
    // the guest closed first: its port is free at once
    let (_tx, rx) = channel();
    nat.tcp_in_with_connect(&[2; 6], &GUEST, &HOST, &segment(50, 0, SYN, &[]), 7, |_| Some(rx));
    assert_eq!(nat.tcp.len(), 1);
    assert!(matches!(nat.tcp[0].transport, Transport::Connecting(_)));
}

#[test]
fn the_syn_ack_follows_the_hosts_connect_and_a_refusal_resets() {
    let (socket, _host) = socket_pair();
    let (tx, rx) = channel(); tx.send(Ok(socket)).unwrap();
    let mut nat = Nat::new(false);
    nat.tcp.push(flow(Transport::Connecting(Some(rx))));
    assert!(guest(&mut nat, &segment(199, 0, SYN, &[]), 0).is_empty(), "nothing to answer yet");
    let syn_ack = nat.poll(0);
    assert_eq!(read(&syn_ack[0]), (SYN | ACK, 99, 200, &[][..]));
    let (tx, rx) = channel(); tx.send(Err(ErrorKind::ConnectionRefused.into())).unwrap();
    let mut nat = Nat::new(false);
    nat.tcp.push(flow(Transport::Connecting(Some(rx))));
    assert_eq!(read(&nat.poll(0)[0]).0, RST | ACK);
    assert!(nat.tcp.is_empty());
    assert_eq!(nat.tcp_refused, 1);
}

#[test]
fn a_full_table_makes_room_for_a_new_connection_once_the_host_connects() {
    // Inject admission results so concurrent real workers cannot affect this test.
    let mut nat = Nat::new(false);
    for port in 0..MAX_FLOWS {
        let mut c = open_flow(Transport::Connected(None)); c.conn.ends.guest_port = 10_000 + port as u16; c.last_activity_us = 100 - port as u64;
        nat.tcp.push(c);
    }
    nat.tcp[5].transport = Transport::TimeWait;
    nat.tcp_in_with_connect(&[2; 6], &GUEST, &HOST, &segment(199, 0, SYN, &[]), 0, |_| None);
    assert!(nat.tcp.iter().all(|c| c.conn.ends.guest_port != 1234), "no connect to spare: nothing changes");
    let (_tx, rx) = channel();
    nat.tcp_in_with_connect(&[2; 6], &GUEST, &HOST, &segment(199, 0, SYN, &[]), 0, |_| Some(rx));
    assert!(nat.tcp.iter().all(|c| c.conn.ends.guest_port != 10_005), "a connection that is over goes first");
    nat.tcp.last_mut().unwrap().conn.ends.guest_port = 1;
    nat.tcp.last_mut().unwrap().last_activity_us = 200;
    let (_tx, rx) = channel();
    nat.tcp_in_with_connect(&[2; 6], &GUEST, &HOST, &segment(199, 0, SYN, &[]), 200, |_| Some(rx));
    assert_eq!((nat.tcp.len(), nat.tcp_evicted), (MAX_FLOWS, 1));
    assert!(nat.tcp.iter().all(|c| c.conn.ends.guest_port != 10_000 + MAX_FLOWS as u16 - 1), "then the one quiet for longest");
}

#[test]
fn a_quiet_connection_outlives_two_hours_and_then_a_segment_is_refused() {
    let mut nat = Nat::new(false);
    let (socket, _host) = socket_pair();
    nat.tcp.push(open_flow(Transport::Connected(Some(socket))));
    nat.poll(7_200_000_000);
    assert_eq!(nat.tcp.len(), 1, "RFC 5382: at least 2 h 4 min");
    nat.poll(TCP_IDLE_US);
    assert!(nat.tcp.is_empty());
    assert_eq!(read(&guest(&mut nat, &segment(200, 100, ACK, b"late"), TCP_IDLE_US + 1)[0]), (RST, 100, 0, &[][..]));
}

#[test]
fn large_datagrams_come_in_fragments() {
    let peer = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    peer.set_read_timeout(Some(std::time::Duration::from_secs(1))).unwrap();
    let mut nat = Nat::new(false);
    nat.udp_out(&[2; 6], &GUEST, 1234, &HOST, &HOST, peer.local_addr().unwrap().port(), b"go", 0);
    let mut bytes = [0; 8];
    let (_, from) = peer.recv_from(&mut bytes).unwrap();
    let big: Vec<u8> = (0..4000u32).map(|i| i as u8).collect();
    peer.send_to(&big, from).unwrap();
    let frames = poll_ready(&mut nat, 1);
    assert_eq!(frames.iter().map(|f| f.len() - 34).collect::<Vec<_>>(), [1480, 1480, 4008 - 2960]);
    let flags: Vec<u16> = frames.iter().map(|f| u16::from_be_bytes([f[20], f[21]])).collect();
    assert_eq!(flags, [0x2000, 0x2000 | 185, 370]);
    assert!(frames.iter().all(|f| crate::net::packet::checksum(&f[14..34], 0) == 0 && f[18..20] == frames[0][18..20]));
}

#[test]
fn a_loaded_flow_list_grows_to_the_saved_one() {
    // the world's own endpoints hold flows without host sockets: a snapshot saves them, and a
    // machine that had fewer when it was built makes the missing ones on load
    let mut saved = vec![open_flow(Transport::TimeWait), open_flow(Transport::Connected(None))];
    saved[1].conn.data(vec![1, 2, 3], 5);
    let mut s = emu_snap::Snapper::saver();
    emu_snap::Snap::snap(&mut saved, &mut s);
    let mut loaded: Vec<Tcp> = Vec::new();
    let mut l = emu_snap::Snapper::loader(s.finish().unwrap());
    emu_snap::Snap::snap(&mut loaded, &mut l);
    l.finish().unwrap();
    assert_eq!(loaded.len(), 2);
    assert!(matches!(loaded[1].transport, Transport::Connected(None)));
    assert!(!loaded[1].conn.all_acked());
}
