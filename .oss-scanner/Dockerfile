# Build and test image for Anthropic OSS Scanner enrollment.
#
# The scanner builds this image with network access, then audits the source in
# an isolated VM without network access. This is a source/test build, not the
# signed release build.
FROM rust:1-trixie

ENV DEBIAN_FRONTEND=noninteractive \
    CI=true \
    CARGO_BUILD_JOBS=4 \
    RUSTFLAGS="-C force-frame-pointers=yes"

RUN apt-get update && apt-get install -y --no-install-recommends \
      build-essential ca-certificates curl wget file git pkg-config libssl-dev \
      libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev \
      librsvg2-dev libxdo-dev patchelf nodejs npm iproute2 lsof \
    && rm -rf /var/lib/apt/lists/*

COPY . /src
WORKDIR /src

# Fetch everything the offline audit needs.
RUN cargo fetch --locked
RUN cargo fetch --locked --manifest-path apps/desktop/src-tauri/Cargo.toml

RUN npm ci --prefix apps/desktop
RUN npm ci --prefix extensions/vscode

RUN npm run build --prefix apps/desktop
RUN npm run compile --prefix extensions/vscode

ENV CARGO_NET_OFFLINE=true

RUN cargo test --workspace --locked
RUN cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml --locked
