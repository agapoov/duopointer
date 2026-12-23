# GTK4 MR #1 Draft — `wayland: Use the seat with the latest implicit grab for popups`

**Target:** `https://gitlab.gnome.org/GNOME/gtk` (branch: `main`)  
**Patch file:** `0001-wayland-Use-the-seat-with-the-latest-implicit-grab-f.patch`

## Problem
On Wayland compositors with more than one `wl_seat` (e.g. Weston multi-seat, Sway with multiple `seat` configs, or multi-pointer setups), clicking to open an autohide popup/popover/menu using a secondary seat fails or behaves inconsistently:
1. `gdk_wayland_surface_present_popup()` unconditionally calls `gdk_display_get_default_seat()` and passes it to `gdk_seat_grab()`, which sets `popup->grab_input_seat` to `seat0`.
2. `gdk_wayland_surface_create_xdg_popup()` then calls `xdg_popup_grab()` using `seat0` and `seat0`'s (stale) serial rather than the seat that actually generated the click/press.
3. `gdk_wayland_popup_hide_surface()` unconditionally calls `gdk_seat_ungrab()` on `default_seat` rather than `popup->grab_input_seat`.

## Solution
* Introduce a small helper `find_latest_implicit_grab_seat()` in `gdk/wayland/gdkpopup-wayland.c` that iterates `gdk_display_list_seats()` and picks the seat with the most recent non-zero `_gdk_wayland_seat_get_last_implicit_grab_serial()` (using wrap-safe signed serial comparison), falling back to `gdk_display_get_default_seat()` when no implicit grab serial is recorded.
* Use `popup->grab_input_seat` (with fallback to `default_seat`) in `gdk_wayland_popup_hide_surface()`.

## Compatibility & Risk
* **Single-seat setups:** Identical behavior (`gdk_display_list_seats()` has 1 seat, or falls back to `default_seat`).
* **ABI / API:** No public API or ABI changes.
* **Follow-ups:** Tested against multi-seat Wayland compositors before submission; will add a GDK unit test once compiled in the VM test environment.
