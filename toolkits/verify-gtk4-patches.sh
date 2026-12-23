#!/usr/bin/env bash
set -euo pipefail

# Reproducible isolated build & verification of DuoPointer's upstream GTK4 patches in Docker.
# Never modifies host system libraries.

PROJ="$(cd "$(dirname "$0")/.." && pwd)"
PATCH_DIR="$PROJ/patches/gtk4"

exec docker run --rm \
  -v "$PATCH_DIR:/patches:ro" \
  fedora:rawhide bash -c '
    set -euo pipefail
    dnf -y install git meson ninja-build gcc g++ pkgconf-pkg-config \
      wayland-devel wayland-protocols-devel libxkbcommon-devel libdrm-devel mesa-libEGL-devel gettext \
      glib2-devel pango-devel cairo-devel cairo-gobject-devel graphene-devel gdk-pixbuf2-devel \
      libepoxy-devel libpng-devel libjpeg-turbo-devel libtiff-devel \
      python3-docutils sassc
    git clone --depth 1 https://gitlab.gnome.org/GNOME/gtk.git /tmp/gtk
    cd /tmp/gtk
    git apply /patches/0001-wayland-Use-the-seat-with-the-latest-implicit-grab-f.patch
    git apply /patches/0002-wayland-Use-the-seat-with-the-latest-implicit-grab-f.patch
    meson setup _build \
      -Dwayland-backend=true \
      -Dx11-backend=false \
      -Dvulkan=disabled \
      -Dmedia-gstreamer=disabled \
      -Dprint-cups=disabled \
      -Dintrospection=disabled \
      -Dbuild-demos=false \
      -Dbuild-examples=false \
      -Dbuild-testsuite=false \
      -Ddocumentation=false
    ninja -C _build gdk/libgdk.a
    echo "=== GTK4 GDK WAYLAND PATCHES COMPILED CLEANLY! ==="
  '
