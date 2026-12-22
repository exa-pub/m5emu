# Judges of the emulated world's networks that are not ours, run without a network of their own:
# Wireshark's tshark (scripts/pcap-check.py) and the host's Linux TCP (scripts/net-oracle/tcp.py).
FROM debian:trixie-slim
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends tshark python3 iproute2 && rm -rf /var/lib/apt/lists/*
