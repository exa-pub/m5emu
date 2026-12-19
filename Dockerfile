# syntax=docker/dockerfile:1
#
# The image is one static binary with the mask ROM built in.
#
#   docker build -t m5emu .                                  compiles it here
#   docker run --rm -p 8080:8080 -v "$PWD":/fw m5emu /fw/firmware.bin
#   then open http://127.0.0.1:8080
#
# CI assembles the released multi-architecture image from the binaries it has already built:
# `--build-arg SOURCE=prebuilt` takes dist/m5emu-linux-<arch> from the build context instead.
ARG SOURCE=build

FROM rust:1-slim AS build
RUN apt-get update && apt-get install -y --no-install-recommends curl ca-certificates && rm -rf /var/lib/apt/lists/*
WORKDIR /src
COPY . .
ARG M5EMU_VERSION
RUN sh scripts/fetch-rom.sh rom
# glibc linked in statically, so that the binary runs in the empty image below. The target is
# named so that RUSTFLAGS reach only the binary: a proc-macro (emu-snap-derive) cannot be static.
RUN target=$(rustc -vV | sed -n 's/^host: //p') \
 && RUSTFLAGS="-C target-feature=+crt-static" CARGO_PROFILE_RELEASE_STRIP=symbols \
    cargo build --release --locked -p m5emu --features embed-rom --target "$target" \
 && mkdir /out && cp "target/$target/release/m5emu" /out/m5emu

FROM scratch AS prebuilt
ARG TARGETARCH
COPY dist/m5emu-linux-${TARGETARCH} /out/m5emu

FROM ${SOURCE} AS binary

FROM scratch
COPY --from=binary /out/m5emu /m5emu
COPY LICENSE THIRD_PARTY.md /
COPY licenses /licenses
EXPOSE 8080
# inside a container the page has to be reachable from outside it; requests must still address
# it as localhost or by IP address (published ports do), or by a name given with --allow-host
ENTRYPOINT ["/m5emu", "--listen", "0.0.0.0"]
