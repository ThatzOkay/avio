# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.4](https://github.com/ThatzOkay/avio/compare/v0.1.3...v0.1.4) - 2026-12-12

### Added

- *(dongle)* wait for the dongle's phone event and add a Dongle settings page
- *(debug)* write library log output to a debug log file

### Other

- drop the Microsoft apt source before apt-get update
- *(deps)* track gpui-fast main instead of a pinned rev

## [0.1.3](https://github.com/ThatzOkay/avio/compare/v0.1.2...v0.1.3) - 2026-12-08

### Added

- *(settings)* updates tab that installs releases, and a dev version string

### Fixed

- *(store)* keep state pushed before the store is initialised

## [0.1.2](https://github.com/ThatzOkay/avio/compare/v0.1.1...v0.1.2) - 2026-12-08

### Fixed

- *(build)* only depend on BlueZ, NetworkManager and PulseAudio crates on Linux

## [0.1.1](https://github.com/ThatzOkay/avio/compare/v0.1.0...v0.1.1) - 2026-12-08

### Other

- *(avio)* release v0.1.0

## [0.1.0](https://github.com/ThatzOkay/avio/releases/tag/v0.1.0) - 2026-12-08

### Fixed

- *(ci)* let release-plz release the publish = false crate through git tags

### Other

- find lld through -B and cast in the fdk-aac bridge instead of patching upstream
- link musl builds with lld and fix fdk-aac on 32-bit targets
- build the gst-host bin from its own package on Windows and macOS
- fetch the musl cross toolchain from a mirror release
- add CI, release-plz and release builds for every target
- build musl for armv7, arm64, x86 and x86_64 from one Dockerfile
- initial import
