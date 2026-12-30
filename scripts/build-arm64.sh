#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
# Build on Debian Linux with gcc-aarch64-linux-gnu, ARM64 fontconfig/xkbcommon
# development packages and rustup target aarch64-unknown-linux-gnu installed.
export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc
export PKG_CONFIG_ALLOW_CROSS=1
export PKG_CONFIG_PATH_aarch64_unknown_linux_gnu=/usr/lib/aarch64-linux-gnu/pkgconfig
export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUSTFLAGS='-C target-cpu=cortex-a53'
cargo build --release --locked --target aarch64-unknown-linux-gnu
