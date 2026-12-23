# GTK 4 Wayland Multi-Seat Audit (`main`)

Audit of upstream `https://gitlab.gnome.org/GNOME/gtk` (`main`) for atomic multi-seat bugfixes.

## Findings in `gdk/wayland/`

1. **Autohide popup grab/ungrab hardcodes `default_seat` ([GNOME/gtk#8652](https://gitlab.gnome.org/GNOME/gtk/-/work_items/8652)):**
   * `gdk/wayland/gdkpopup-wayland.c` (`gdk_wayland_surface_present_popup()` & `gdk_wayland_popup_hide_surface()`) hardcode `gdk_display_get_default_seat()`.
   * Fix (`patches/gtk4/0001-...patch`): shared `gdk_wayland_display_get_last_implicit_grab_seat()` in `gdkseat-wayland.c`, parent popup seat preservation for nested popups, `g_set_weak_pointer`/`g_clear_weak_pointer` + `dispose` to prevent UAF on seat hot-unplug, and clearing `grab_input_seat` on hide for reused popups.
2. **Titlebar gestures hardcode `default_seat` ([GNOME/gtk#8653](https://gitlab.gnome.org/GNOME/gtk/-/work_items/8653)):**
   * `gdk/wayland/gdktoplevel-wayland.c` (`gdk_wayland_toplevel_titlebar_gesture()`) hardcodes `gdk_display_get_default_seat()`.
   * Fix (`patches/gtk4/0002-...patch`): reuse `gdk_wayland_display_get_last_implicit_grab_seat (surface->display, &serial)`.
3. **Follow-up widget sites (`gtk/`):**
   * Remaining `gdk_display_get_default_seat()` calls in `gtkwindow.c`, `gtkpopover.c`, `gtktooltip.c`, `gtktext.c`, `gtktextview.c` to be addressed incrementally after the `gdk/wayland/` fixes land.
