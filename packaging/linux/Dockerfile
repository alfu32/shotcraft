# Native builds happen here, not against the newer hosted runner's glibc.
FROM ubuntu:18.04@sha256:152dc042452c496007f07ca9127571cb9c29697f42acbfad72324b2bb2e43c98
ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update -qq && apt-get install -y --no-install-recommends \
    build-essential pkg-config libx11-dev libx11-xcb-dev libxcursor-dev \
    libxrandr-dev libxi-dev libxrender-dev libgl1-mesa-dev libegl1-mesa-dev \
    libxkbcommon-x11-dev libwayland-dev libwayland-egl1-mesa xkb-data \
    libxcb1-dev python3.8 ca-certificates curl git patchelf binutils \
    && ln -s /usr/bin/python3.8 /usr/local/bin/python3 \
    && rm -rf /var/lib/apt/lists/*
ENV PATH=/opt/rust/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin \
    CARGO_HOME=/cargo CARGO_TARGET_DIR=/build CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=0
WORKDIR /src
