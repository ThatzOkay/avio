#!/usr/bin/env bash
# Build the app against musl (Alpine) into ./out_musl_<arch>/ (avio + gst-host).
# Usage: ./build-musl.sh [armv7|arm64|x86|x86_64]   (default: armv7)
set -euo pipefail
cd "$(dirname "$0")"

arch="${1:-armv7}"
case "$arch" in
    armv7)  platform=linux/arm/v7; target=armv7-unknown-linux-musleabihf; musl=arm-linux-musleabihf ;;
    arm64)  platform=linux/arm64/v8; target=aarch64-unknown-linux-musl; musl=aarch64-linux-musl ;;
    x86)    platform=linux/386; target=i686-unknown-linux-musl; musl=i686-linux-musl ;;
    x86_64) platform=linux/amd64; target=x86_64-unknown-linux-musl; musl=x86_64-linux-musl ;;
    *) echo "usage: $0 [armv7|arm64|x86|x86_64]" >&2; exit 2 ;;
esac

docker build -f Dockerfile.musl \
    --build-arg SYSROOT_PLATFORM="$platform" \
    --build-arg RUST_TARGET="$target" \
    --build-arg MUSL_TRIPLE="$musl" \
    --build-arg JOBS="$(( $(nproc) - 4 > 0 ? $(nproc) - 4 : 1 ))" \
    --target artifact --output "type=local,dest=out_musl_${arch}" .
