//! The relay's TCP against a Linux kernel's: the transcripts of `scripts/net-oracle/tcp.py`
//! (crates/world/tests/tcp) hold what a guest sent a server on the kernel and what the kernel
//! answered. The same input goes to the relay, in front of one of the world's servers.
use super::*;
use crate::net::tcp::{FIN, PSH};

/// The world's HTTP server: it takes what it gets and says nothing of itself (`Endpoint::say`).
const SERVER: [u8; 4] = [10, 0, 2, 103];
const GUEST: [u8; 4] = [10, 0, 2, 15];
const GUEST_ISN: u32 = 0x1000_0000;
/// How far the relay's timing may be off the kernel's: its poll and the kernel's timer ticks, and a
/// share of the time a timer ran.
const SLACK_MS: f64 = 25.0;
const SLACK: f64 = 0.15;

#[derive(Debug, PartialEq, Clone)]
struct Said { flags: String, seq: u32, ack: u32, len: usize, shut: bool }

fn field(words: &[&str], name: &str) -> Option<u32> {
    words.iter().find_map(|w| w.strip_prefix(name)?.strip_prefix('=')).map(|v| v.parse().unwrap())
}

fn guest_segment(words: &[&str], iss: u32) -> Vec<u8> {
    let flags = words[0].chars().map(|c| match c { 'F' => FIN, 'S' => SYN, 'R' => RST, 'P' => PSH, _ => ACK }).sum::<u8>();
    let mut t = vec![0x04, 0xd2, 0, 80];
    t.extend_from_slice(&GUEST_ISN.wrapping_add(field(words, "seq").unwrap()).to_be_bytes());
    t.extend_from_slice(&if flags & ACK != 0 { iss.wrapping_add(field(words, "ack").unwrap_or(0)) } else { 0 }.to_be_bytes());
    let mss = field(words, "mss");
    t.extend_from_slice(&[if mss.is_some() { 0x60 } else { 0x50 }, flags]);
    t.extend_from_slice(&(field(words, "win").unwrap_or(0) as u16).to_be_bytes());
    t.extend_from_slice(&[0; 4]);
    if let Some(m) = mss { t.extend_from_slice(&[2, 4]); t.extend_from_slice(&(m as u16).to_be_bytes()); }
    t.resize(t.len() + field(words, "len").unwrap_or(0) as usize, 0);
    t
}

/// What the relay says, as a transcript tells it.
fn said(frame: &[u8], iss: &mut u32) -> Said {
    let t = &frame[34..];
    let d = |i: usize| u32::from_be_bytes(t[i..i + 4].try_into().unwrap());
    let flags = t[13];
    if flags & SYN != 0 { *iss = d(4); }
    let names = [(SYN, 'S'), (FIN, 'F'), (RST, 'R'), (ACK, 'A')].iter().filter(|(f, _)| flags & f != 0).map(|(_, c)| c).collect();
    Said { flags: names, seq: d(4).wrapping_sub(*iss), ack: if flags & ACK != 0 { d(8).wrapping_sub(GUEST_ISN) } else { 0 }, len: t.len() - (t[12] >> 4) as usize * 4,
           shut: flags & RST == 0 && t[14..16] == [0, 0] }
}

fn play(name: &str, transcript: &str) -> Vec<String> {
    let mut nat = Nat::endpoints(false);
    let (mut iss, mut now_us) = (0, 0u64);
    let (mut expected, mut got, mut inputs): (Vec<(f64, Said)>, Vec<(f64, Said)>, Vec<f64>) = Default::default();
    for line in transcript.lines().filter(|l| !l.starts_with('#')) {
        let words: Vec<&str> = line.split(' ').collect();
        let at_ms: f64 = words[0].parse().unwrap();
        if words[1] == "<" {
            expected.push((at_ms, Said { flags: words[2].into(), seq: field(&words, "seq").unwrap(), ack: field(&words, "ack").unwrap(), len: field(&words, "len").unwrap() as usize, shut: words.contains(&"win=0") }));
            continue;
        }
        let at_us = (at_ms * 1000.0) as u64;
        while now_us + 500 <= at_us {
            now_us += 500;
            for f in nat.poll(now_us) { let s = said(&f, &mut iss); got.push((now_us as f64 / 1000.0, s)); }
        }
        inputs.push(at_ms);
        let mut flow = |bytes: usize, closes: bool| { let id = nat.tcp.last().unwrap().id; nat.boundary.endpoint(id).unwrap().say(bytes, closes); };
        match words[1] {
            ">" => for f in nat.tcp_in(&[2; 6], &GUEST, &SERVER, &guest_segment(&words[2..], iss), at_us) { let s = said(&f, &mut iss); got.push((at_ms, s)); },
            "app" if words[2] == "send" => flow(words[3].parse().unwrap(), false),
            "app" if words[2] == "close" => flow(0, true),
            "end" => {}
            other => panic!("{name}: {other}?"),
        }
    }
    let mut wrong = Vec::new();
    for i in 0..expected.len().max(got.len()) {
        match (expected.get(i), got.get(i)) {
            (Some((te, e)), Some((tg, g))) => {
                // how long the kernel's timer ran: since the last input
                let since = inputs.iter().rev().find(|t| **t <= *te).copied().unwrap_or(0.0);
                if e != g || (te - tg).abs() > SLACK_MS + SLACK * (te - since) { wrong.push(format!("{name}: {te} ms: Linux {e:?}; the relay at {tg} ms: {g:?}")); }
            }
            (e, g) => wrong.push(format!("{name}: Linux {e:?}; the relay {g:?}")),
        }
    }
    wrong
}

#[test]
fn the_relay_answers_as_a_linux_kernel_does() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/tcp");
    let mut files: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    files.sort();
    assert!(files.len() > 15);
    let wrong: Vec<String> = files.iter().filter(|f| f.file_stem().unwrap() != "no-connection")
        .flat_map(|f| play(&f.file_stem().unwrap().to_string_lossy(), &std::fs::read_to_string(f).unwrap())).collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn segments_of_no_connection_are_refused_as_a_linux_kernel_does() {
    // no server listens: what the closed network answers (`VirtualNet::tcp_reject`)
    let transcript = include_str!("../../../tests/tcp/no-connection.txt");
    let (mut sent, mut got, mut expected): (usize, Vec<String>, Vec<String>) = Default::default();
    for line in transcript.lines().filter(|l| !l.starts_with('#')) {
        let words: Vec<&str> = line.split(' ').collect();
        match words[1] {
            "<" => expected.push(words[2..].join(" ")),
            ">" => {
                sent += 1;
                let t = guest_segment(&words[2..], 0);
                let ends = Ends { guest_mac: [2; 6], guest_ip: GUEST, guest_port: 1234, dst_ip: SERVER, dst_port: 80 };
                if let Some(f) = ends.refuse(&Segment::parse(&t).unwrap()) { let s = said(&f, &mut 0); got.push(format!("{} seq={} ack={} len={}", s.flags, s.seq, s.ack, s.len)); }
            }
            _ => {}
        }
    }
    assert_eq!((sent, got), (5, expected));
}
