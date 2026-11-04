#!/usr/bin/env bash
# Runs the Linux half of .github/workflows/distribution.yaml on this computer, in the same
# containers, without publishing anything. All output stays in target/.
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT=$PWD
TARGET=x86_64-unknown-linux-gnu
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
SHA=0000000000000000000000000000000000000000

docker build -q -t shotcraft-build -f packaging/linux/Dockerfile .
mkdir -p target/linux-validate target/linux-build target/linux-cargo target/release-assets target/installer-tools
SYSROOT=$(rustc --print sysroot)

echo "== Locked Rust checks in Ubuntu 18.04"
docker run --rm --user "$(id -u):$(id -g)" \
  -v "$ROOT:/src" -v "$SYSROOT:/opt/rust:ro" \
  -v "$ROOT/target/linux-cargo:/cargo" -v "$ROOT/target/linux-validate:/build" \
  -e CARGO_PROFILE_DEV_DEBUG=0 -e CARGO_PROFILE_DEV_OPT_LEVEL=0 shotcraft-build \
  bash -euc '
    cargo fmt --all --check
    cargo --config "profile.dev.package.\"*\".opt-level=0" test --workspace --locked
    cargo --config "profile.dev.package.\"*\".opt-level=0" clippy --workspace --all-targets --locked -- -D warnings
  '

echo "== Native Linux application and portable archives"
docker run --rm --user "$(id -u):$(id -g)" \
  -v "$ROOT:/src" -v "$SYSROOT:/opt/rust:ro" \
  -v "$ROOT/target/linux-cargo:/cargo" -v "$ROOT/target/linux-build:/build" \
  -e RELEASE_TARGET=$TARGET -e RELEASE_VERSION="$VERSION" -e SOURCE_DATE_EPOCH=1767225600 -e SHOTCRAFT_BUILD_SHA=$SHA \
  shotcraft-build bash -euc '
    cargo build --release --locked -p shotcraft --target "$RELEASE_TARGET"
    test "$(/build/$RELEASE_TARGET/release/shotcraft --version)" = "Shotcraft $RELEASE_VERSION"
    native=$(mktemp -d)/native
    python3 scripts/release/native_linux.py --target "$RELEASE_TARGET" \
      --binary "/build/$RELEASE_TARGET/release/shotcraft" --output "$native" --max-glibc 2.27
    python3 scripts/release/portable.py --target "$RELEASE_TARGET" \
      --binary "/build/$RELEASE_TARGET/release/shotcraft" --native "$native" --output /src/target/release-assets
  '
ls -la target/release-assets
