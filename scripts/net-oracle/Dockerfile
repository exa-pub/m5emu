# Judges of the emulated world's networks that are not ours, run without a network of their own:
# Wireshark's tshark (scripts/pcap-check.py) and the host's Linux TCP (scripts/net-oracle/tcp.py).
FROM debian:trixie-20251020-slim@sha256:66b37a5078a77098bfc80175fb5eb881a3196809242fd295b25502854e12cbec
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends tshark python3 iproute2 && rm -rf /var/lib/apt/lists/*
