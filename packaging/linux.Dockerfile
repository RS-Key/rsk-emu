# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (C) 2026 RS-Key contributors

# Link against the oldest supported glibc. A newer linker can pick up
# versioned imports even for optional libc functions in the Rust runtime.
FROM rust:1.99.1-slim-bookworm@sha256:f2c004e3d2d8b547e8cf7ffbc29205385f4e71d23e53e4e383065db5e9f822cd

RUN apt-get update && apt-get install -y --no-install-recommends \
    git pkg-config libudev-dev libpcsclite-dev \
    && test "$(getconf GNU_LIBC_VERSION)" = 'glibc 2.36' \
    && rustc --version | grep -q '^rustc 1\.99\.1 '
