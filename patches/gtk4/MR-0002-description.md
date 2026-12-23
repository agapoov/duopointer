# GTK4 MR #2 Draft — `wayland: Use the seat with the latest implicit grab for titlebar gestures`

**Target:** `https://gitlab.gnome.org/GNOME/gtk` (branch: `main`)  
**Patch file:** `0002-wayland-Use-the-seat-with-the-latest-implicit-grab-f.patch`  
*(Independent of MR #1 so maintainers can review and merge in any order; if both are accepted, `find_latest_implicit_grab_seat()` can optionally be consolidated into `gdkseat-wayland.c`.)*

## Problem
In `gdk/wayland/gdktoplevel-wayland.c`, `gdk_wayland_toplevel_titlebar_gesture()` unconditionally fetches `gdk_display_get_default_seat (surface->display)` and sends `gtk_surface1_titlebar_gesture()` with that seat and its implicit grab serial. On multi-seat Wayland compositors, titlebar gestures triggered by a secondary `wl_seat` send the wrong seat and stale serial and are rejected by the compositor.

## Solution
Select the seat with the latest non-zero `_gdk_wayland_seat_get_last_implicit_grab_serial()` across `gdk_display_list_seats()` (with wrap-safe serial comparison and fallback to `gdk_display_get_default_seat()`).

## Compatibility & Risk
* Zero public API/ABI changes.
* Identical behavior on single-seat systems.
