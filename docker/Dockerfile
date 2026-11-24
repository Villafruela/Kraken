# Image de compilation (et de test) de Kraken pour Linux — Ubuntu 22.04 : glibc 2.35, donc des paquets
# qui tournent aussi sur les distributions un peu anciennes (Ubuntu 22.04+, Debian 12, Fedora 36+, Mint 21…).
FROM ubuntu:22.04
ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update && apt-get install -y --no-install-recommends \
      build-essential curl wget file ca-certificates pkg-config libssl-dev git xz-utils rpm patchelf \
      libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev libayatana-appindicator3-dev libxdo-dev \
      libgstreamer1.0-dev libgstreamer-plugins-base1.0-dev gstreamer1.0-plugins-base gstreamer1.0-plugins-good gstreamer1.0-libav \
      xvfb xauth dbus-x11 imagemagick poppler-utils ffmpeg fontconfig fonts-dejavu fonts-liberation2 \
    && rm -rf /var/lib/apt/lists/*
RUN curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain stable
ENV PATH=/root/.cargo/bin:$PATH
ARG NODE=v20.18.0
RUN arch=$(dpkg --print-architecture); case $arch in amd64) n=x64;; arm64) n=arm64;; esac; \
    curl -fsSL https://nodejs.org/dist/$NODE/node-$NODE-linux-$n.tar.xz | tar -xJ -C /opt \
    && ln -s /opt/node-$NODE-linux-$n/bin/node /usr/local/bin/node \
    && ln -s /opt/node-$NODE-linux-$n/bin/npm /usr/local/bin/npm \
    && ln -s /opt/node-$NODE-linux-$n/bin/npx /usr/local/bin/npx
RUN npm install -g @tauri-apps/cli@2 && ln -sf /opt/node-*/bin/tauri /usr/local/bin/tauri
# linuxdeploy (AppImage) est lui-même une AppImage : sans FUSE dans Docker, on la fait s'extraire
ENV APPIMAGE_EXTRACT_AND_RUN=1 NO_STRIP=1
WORKDIR /src
