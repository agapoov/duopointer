#!/usr/bin/env bash
set -euo pipefail

# Reproducible isolated build & verification of DuoPointer's upstream Qt 6 patch in Docker.
# Never modifies host system libraries.

PROJ="$(cd "$(dirname "$0")/.." && pwd)"
PATCH_DIR="$PROJ/patches/qt6"

exec docker run --rm \
  -v "$PATCH_DIR:/patches:ro" \
  fedora:rawhide bash -c '
    set -euo pipefail
    dnf -y install git cmake ninja-build gcc g++ pkgconf-pkg-config perl \
      wayland-devel wayland-protocols-devel libxkbcommon-devel \
      fontconfig-devel freetype-devel glib2-devel libpng-devel zlib-devel \
      pcre2-devel double-conversion-devel harfbuzz-devel
    git clone --depth 1 --branch dev https://github.com/qt/qtbase.git /tmp/qtbase
    cd /tmp/qtbase
    git apply --check /patches/0001-Wayland-Register-and-track-a-per-seat-mouse-QPointin.patch
    git apply /patches/0001-Wayland-Register-and-track-a-per-seat-mouse-QPointin.patch
    cmake -S . -B _build -G Ninja \
      -DCMAKE_BUILD_TYPE=Release \
      -DQT_BUILD_TESTS=OFF \
      -DQT_BUILD_EXAMPLES=OFF \
      -DFEATURE_widgets=OFF \
      -DFEATURE_sql=OFF \
      -DFEATURE_network=OFF \
      -DFEATURE_xml=OFF \
      -DFEATURE_dbus=OFF \
      -DFEATURE_printsupport=OFF \
      -DFEATURE_concurrent=OFF \
      -DINPUT_opengl=no \
      -DFEATURE_vulkan=OFF \
      -DFEATURE_xcb=OFF \
      -DFEATURE_icu=OFF \
      -DFEATURE_wayland=ON
    ninja -C _build WaylandClient QWaylandIntegrationPlugin
    echo "=== QT6 WAYLAND CLIENT PATCH COMPILED CLEANLY! ==="
  '
