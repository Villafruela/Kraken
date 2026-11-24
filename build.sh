#!/bin/bash
# Compile Kraken pour Linux dans Docker et range les paquets dans dist/<arch>/ (AppImage, .deb, .rpm).
#   ./build.sh            -> arm64 et x86_64
#   ./build.sh arm64      -> une seule architecture (arm64 | amd64)
# L'AppImage ne se construit pas sous émulation (linuxdeploy) : .deb et .rpm sont produits quand même.
# Les compilations se font dans une copie de travail hors du dossier synchronisé (caches Docker persistants).
set -euo pipefail
cd "$(dirname "$0")"
HERE="$PWD"
if [ -d ../Kraken/web ]; then bash ./prepare.sh; else echo "../Kraken absent : web/ du dépôt utilisé tel quel"; fi
ARCHS=${1:-"arm64 amd64"}
WORK="${KRAKEN_WORK:-$HOME/.cache/kraken-linux-build}"
mkdir -p "$WORK/src"
rsync -a --delete --exclude dist --exclude target --exclude node_modules "$HERE/" "$WORK/src/"
for arch in $ARCHS; do
  img="kraken-linux-build:$arch"
  docker build --platform "linux/$arch" -t "$img" "$HERE/docker"
  docker run --rm --platform "linux/$arch" \
    -v "$WORK/src:/src" \
    -v "kraken-cargo-$arch:/root/.cargo/registry" \
    -v "kraken-target-$arch:/src/src-tauri/target" \
    -w /src "$img" \
    bash -c 'rm -rf src-tauri/target/release/bundle; tauri build --bundles deb,rpm 2>&1 | tail -40; mkdir -p /src/dist-out; rm -rf /src/dist-out/*; cp src-tauri/target/release/bundle/deb/*.deb src-tauri/target/release/bundle/rpm/*.rpm /src/dist-out/; (tauri build --bundles appimage > /src/appimage.log 2>&1 && cp src-tauri/target/release/bundle/appimage/*.AppImage /src/dist-out/) || echo "AppImage non produite (normal sous émulation) : voir appimage.log"; cp src-tauri/target/release/kraken /src/dist-out/kraken-bin; ls -la /src/dist-out'
  mkdir -p "dist/$arch"
  rm -f "dist/$arch"/*
  cp "$WORK/src/dist-out/"* "dist/$arch/"
done
ls -la dist/*
