#!/usr/bin/env bash
# Build the app for Surface RT (linux/arm/v7) into ./out_*/ (avio_qt + gst-host)
set -euo pipefail
cd "$(dirname "$0")"
# QEMU's binfmt handler for armv7 is lost on every reboot, and the build then dies with
# "exec format error"; re-register it when it's missing.
if [ ! -e /proc/sys/fs/binfmt_misc/qemu-arm ]; then
    docker run --privileged --rm tonistiigi/binfmt --install arm
fi
docker build -f Dockerfile.musl --platform linux/arm/v7 \
    --build-arg JOBS="$(( $(nproc) - 4 > 0 ? $(nproc) - 4 : 1 ))" \
    --target artifact --output type=local,dest=out_musl_armv7 .
