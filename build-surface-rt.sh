#!/usr/bin/env bash
# Build the app for Surface RT (32-bit ARMv7, musl) into ./out_musl_armv7/ (avio + gst-host)
set -euo pipefail
cd "$(dirname "$0")"
# QEMU's binfmt handler for armv7 is lost on every reboot, and the Alpine package step of the build
# then dies with "exec format error"; re-register it when it's missing.
if [ ! -e /proc/sys/fs/binfmt_misc/qemu-arm ]; then
    docker run --privileged --rm tonistiigi/binfmt --install arm
fi
exec ./build-musl.sh armv7
