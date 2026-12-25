# What builds esp-hal's on-target tests (scripts/esp-hal-tests.py): the toolchain, espflash and
# defmt-print of the pinned esp-hal commit's CI (.github/actions/setup-toolchains). The tests of the
# RISC-V chips build with the same compiler, a nightly too, where that CI takes upstream's.
FROM debian:trixie-20251020-slim@sha256:66b37a5078a77098bfc80175fb5eb881a3196809242fd295b25502854e12cbec
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl gcc git libc6-dev libudev-dev pkg-config unzip xz-utils && rm -rf /var/lib/apt/lists/*
ENV RUSTUP_HOME=/opt/rustup CARGO_HOME=/opt/cargo PATH=/opt/cargo/bin:$PATH
RUN curl -fsSL https://static.rust-lang.org/rustup/archive/1.28.2/x86_64-unknown-linux-gnu/rustup-init -o /tmp/rustup-init \
 && echo "20a06e644b0d9bd2fbdbfd52d42540bdde820ea7df86e92e533c073da0cdd43c  /tmp/rustup-init" | sha256sum -c \
 && chmod +x /tmp/rustup-init && /tmp/rustup-init -y --no-modify-path --profile minimal --default-toolchain none && rm /tmp/rustup-init
RUN curl -fsSL https://github.com/esp-rs/espup/releases/download/v0.19.0/espup-x86_64-unknown-linux-gnu -o /opt/cargo/bin/espup \
 && echo "f31411c64dffff4da0f0e23c432b9a5fda48942ff8695b8b21009ceb7007bcc0  /opt/cargo/bin/espup" | sha256sum -c && chmod +x /opt/cargo/bin/espup \
 && curl -fsSL https://github.com/esp-rs/espflash/releases/download/v4.7.0/espflash-x86_64-unknown-linux-gnu.zip -o /tmp/espflash.zip \
 && echo "8ab3bafeb212ccb1d7a9c422936b9bc86f8b00fe2731053ed8ab875c8d2f0c4d  /tmp/espflash.zip" | sha256sum -c && unzip -q /tmp/espflash.zip -d /opt/cargo/bin && rm /tmp/espflash.zip
# xtask asks for `+esp` and, on RISC-V, for `+nightly`, a name rustup does not let a toolchain take
RUN espup install --toolchain-version 1.100.0.0 --targets esp32,esp32s3 --export-file /opt/export-esp.sh \
 && ln -s esp /opt/rustup/toolchains/nightly-x86_64-unknown-linux-gnu && rustup default esp && rm -rf /root/.espup /opt/rustup/tmp
# the C linker's directory, for every bash of this image
ENV BASH_ENV=/opt/export-esp.sh
RUN cargo install --locked --root /opt/cargo defmt-print@1.2.0 && rm -rf /opt/cargo/registry
