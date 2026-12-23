#!/usr/bin/env bash
set -euo pipefail

# Reproducible isolated build & test of DuoPointer's upstream GTK4 patches in Docker (Fedora)
# Never modifies host system libraries.

PROJ="$(cd "$(dirname "$0")/.." && pwd)"
PATCH_DIR="$PROJ/patches/gtk4"

exec docker run --rm -it \
  -v "$PATCH_DIR:/patches:ro" \
  fedora:42 bash -c '
    set -euo pipefail
    dnf -y install git meson ninja-build gcc g++ \
      wayland-devel wayland-protocols-devel libxkbcommon-devel \
      glib2-devel pango-devel cairo-devel graphene-devel gdk-pixbuf2-devel \
      libepoxy-devel libX11-devel libXi-devel libXext-devel libXrandr-devel \
      libXcursor-devel libXdamage-devel libXfixes-devel \
      python3-docutils sassc
    git clone --depth 1 https://gitlab.gnome.org/GNOME/gtk.git /tmp/gtk
    cd /tmp/gtk
    git apply /patches/0001-wayland-Use-the-seat-with-the-latest-implicit-grab-f.patch
    git apply /patches/0002-wayland-Use-the-seat-with-the-latest-implicit-grab-f.patch
    meson setup _build -Dwayland-backend=true -Dx11-backend=false -Dbuild-demos=false -Dbuild-examples=false -Ddocumentation=false
    ninja -C _build gdk/libgdk.a
    echo "=== GTK4 GDK WAYLAND PATCHES COMPILED CLEANLY! ==="
  '
