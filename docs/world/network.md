# The network behind the access points

`crates/world/src/net/` is the network a station reaches through the access point: a small
emulated subnet with its own services, the world's own servers, and a NAT to the host's network.
How what the host hands in is recorded and replayed is in
[README.md](README.md#determinism-and-the-real-network-boundary).

## The emulated subnet

`VirtualNet` uses QEMU's user-mode numbering: the gateway and DHCP server at 10.0.2.2, DNS at
10.0.2.3, the station at 10.0.2.15. It answers ARP, ICMP echo and DHCP (a unicast reply unless
the client asks for a broadcast one, so it travels under the pairwise key; a NAK to a request
for an address of another network).

- **DNS.** On a closed network every name resolves to 10.0.2.3, so lookups find something that
  exists there (NTP in particular); AAAA queries get an empty answer, so IPv6 is skipped. With
  the NAT, queries go to the host's resolver but the answers still come from 10.0.2.3.
- **NTP** answers with the world's epoch plus emulated time; the host's clock enters only as the
  epoch.
- **TCP to the outside** without the NAT is refused at once, so firmware does not sit in a long
  connect timeout.
- **The world's servers** at 10.0.2.100-103 (a source, a sink, an echo and an HTTP server,
  `net/endpoint.rs`) answer at the network's polls in emulated time, so a run with them
  repeats exactly. Tests that should not depend on the host's network use them.
- **A captive portal** (`world net captive on`) makes every name resolve to 10.0.2.104, which
  answers HTTP with a redirect until a POST; other traffic to the outside is refused until then.
- **Pings** (`world net ping every MS`): the gateway pings the station to measure downlink
  latency, for instance under power save; `net ping off` reports the round trips.

## The NAT to the host

`net/nat.rs` relays the guest's TCP and UDP flows through ordinary host sockets, read only at the
network's poll (every 500 µs of emulated time). The world's servers sit behind the same relay.

- **TCP** ends at `net/tcp.rs`, which behaves as a Linux host does: trimming and reassembly of
  what overlaps or comes early, delayed ACKs, slow start and NewReno recovery, a measured and
  backed-off retransmission timer that gives up, window probes, keepalive answers, challenge ACKs,
  TIME-WAIT. A Linux kernel is the judge: `scripts/net-oracle/tcp.py` records what it answers
  a guest (`crates/world/tests/tcp`), and a test plays the same input at the relay. There is no
  window scaling, SACK or timestamps, which ESP-IDF's lwIP does not use by default.
- **Limits.** 64 flows of each kind, the one quiet for longest making room; a quiet TCP connection
  is kept for 2 h 4 min and a UDP flow for 2 min, as [RFC 5382][rfc5382] and [RFC 4787][rfc4787]
  ask of a NAT.
- **What does not go out**: multicast, broadcast, loopback, other addresses of the emulated subnet,
  and packets with a wrong checksum. Fragments are put together, large datagrams for the guest
  come in fragments. A ping to any address is answered by the network itself.
- **A host's failed connect** is a reset, a timeout (4 s) too, where a real path stays silent.

A chip with an Ethernet transport can have the host relay the station's raw Ethernet frames
instead of the emulated subnet answering (`set_ethernet_relay`); `--record` does not keep those.

## Networks of their own

A part that carries its own TCP/IP and offers sockets (a cellular modem driven by AT commands,
`chips::radio::ml307`) is a station on a `VirtualNet` of its own, the operator's, through
`net/stack.rs`: name lookups, TCP connections and UDP datagrams, reported as events. The link is
a cable, not the air, so the stack keeps no retransmission timers. The network has the world's
clock and servers and, when the host's network is reachable and neither `--record` nor
`--replay` is given, a NAT of its own that is not recorded. A modem that carries Ethernet frames
instead (the NT26K on its framed UART, an RNDIS dongle on the S3's USB host port) hands them to
its network as a station does. `BoardModel::networks` hands these networks to the emulator.

[rfc5382]: https://www.rfc-editor.org/rfc/rfc5382#section-5
[rfc4787]: https://www.rfc-editor.org/rfc/rfc4787#section-4.3
