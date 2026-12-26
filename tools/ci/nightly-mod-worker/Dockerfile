FROM ubuntu:24.04
RUN apt-get update && apt-get install -y --no-install-recommends \
    build-essential ca-certificates clang git libasound2-dev libfontconfig1 \
    libudev-dev libvulkan1 libwayland-client0 libx11-xcb1 libxkbcommon-x11-0 \
    patchelf pkg-config python3 xz-utils \
    && rm -rf /var/lib/apt/lists/*
