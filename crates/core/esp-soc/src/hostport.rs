//! The host's end of a serial port of the board: what a program there does to it (bytes, DTR and
//! RTS, the baud rate) queued for the machine, and what the board sends queued for the program.
//! `machine/port.rs` is the other end. One program has a port at a time, as on a computer.
//!
//! Two transports lead here: RFC 2217 over TCP (`rfc2217`), which esptool and pyserial speak, and
//! the WebSocket `GET /api/serial` (`web`), for a page that has no other way to a port.
use std::collections::VecDeque;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

pub mod rfc2217;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PortEvent {
    Open,
    Data(Vec<u8>),
    /// both lines, asserted or not (on the wire an asserted line of a bridge chip is low)
    Lines { dtr: bool, rts: bool },
    Baud(u32),
    Close,
}

/// The baud rate of a port nobody has set: pyserial's default.
pub const DEFAULT_BAUD: u32 = 9600;

#[derive(Default)]
struct State {
    events: VecDeque<PortEvent>,
    /// where the board's bytes go; `None` while the port is closed
    out: Option<Sender<Vec<u8>>>,
}

/// One port, shared between the machine and the transports.
#[derive(Clone, Default)]
pub struct HostPort { state: Arc<Mutex<State>> }

impl HostPort {
    /// A program opens the port: its session, and the board's bytes for it. `None` while another
    /// one has it.
    pub fn open(&self) -> Option<(Session, Receiver<Vec<u8>>)> {
        let mut s = self.state.lock().unwrap();
        if s.out.is_some() { return None; }
        let (tx, rx) = channel();
        s.out = Some(tx);
        s.events.push_back(PortEvent::Open);
        Some((Session { port: self.clone() }, rx))
    }
    /// What the program did since the last call.
    pub fn take(&self) -> Vec<PortEvent> { self.state.lock().unwrap().events.drain(..).collect() }
    /// Bytes from the board; lost while nobody has the port open.
    pub fn send(&self, data: Vec<u8>) {
        if data.is_empty() { return; }
        if let Some(out) = &self.state.lock().unwrap().out { let _ = out.send(data); }
    }
}

/// An open port; dropping it closes the port, and the lines go inactive.
pub struct Session { port: HostPort }

impl Session {
    pub fn act(&self, e: PortEvent) { self.port.state.lock().unwrap().events.push_back(e); }
}

impl Drop for Session {
    fn drop(&mut self) {
        let mut s = self.port.state.lock().unwrap();
        s.out = None;
        s.events.push_back(PortEvent::Close);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_port_has_one_program_at_a_time_and_closes_with_it() {
        let p = HostPort::default();
        p.send(b"lost".to_vec());
        let (s, rx) = p.open().unwrap();
        assert!(p.open().is_none());
        s.act(PortEvent::Data(vec![0xc0, 0]));
        p.send(vec![255]);
        assert_eq!(rx.try_recv(), Ok(vec![255]));
        drop(s);
        assert_eq!(p.take(), [PortEvent::Open, PortEvent::Data(vec![0xc0, 0]), PortEvent::Close]);
        assert!(p.open().is_some() && rx.recv().is_err());
    }
}
