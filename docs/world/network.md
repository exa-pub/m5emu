# The network behind the access points

`crates/world/src/net/` is the network a station reaches through the access point: a small
emulated subnet with its own services, the world's own servers, and a NAT to the host's network.
How what the host hands in is recorded and replayed is in
[README.md](README.md#determinism-and-the-real-network-boundary).

## The emulated subnet

`VirtualNet` uses QEMU's user-mode numbering: the gateway and DHCP server at 10.0.2.2, DNS at
10.0.2.3, the station at 10.0.2.15. It answers ARP, ICMP echo and DHCP (a unicast reply unless
the client asks for a broadcast one, so it travels under the pairwise key).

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
network's poll (every 500 µs of emulated time). Its TCP behaves like a host's where that limits
throughput: it advertises a 64 KiB window and an MSS of 1460, fills the guest's window,
retransmits on three duplicate ACKs (RFC 5681 3.2) and probes a shut window as Linux does. It is
still a small relay: a guest segment that does not start at the next expected byte is dropped
whole (an overlap that also carries new bytes, or one that arrives out of order, waits for the
guest's retransmission), its own retransmission timer is a fixed 300 ms that never backs off or
gives up, a SYN gets no answer while all 64 flows are busy, and there is no window scaling, SACK
or congestion control ([R19](../risks.md)). The world's servers sit behind the same relay, so it
shapes their throughput too.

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
