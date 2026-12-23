Subject: [RFC] Closing multi-seat (N-pointer) gaps across Wayland, GTK4, Qt6, and browsers

Hi wayland-devel,

Wayland's core protocol already models multiple independent input seats cleanly
via `wl_seat` (and `ext-transient-seat-v1` for dynamic/remote seats). However,
when testing true concurrent multi-pointer setups (multiple physical mice,
collaborative sessions, or parallel AI computer-use agents working alongside a
human user), the stack still breaks at several well-defined seams between
compositors, toolkits, and browsers.

To make the discussion concrete, I put together a small open-source testbed and
N-seat Rust Wayland compositor (DuoPointer) with reproducible recordings and a
cross-stack audit:

  https://github.com/alexandra-seredkina/duopointer

Here is what we found and the small, atomic upstream fixes we are preparing:

1. GTK 4 (`gdk/wayland/`):
   - `gdk_wayland_surface_present_popup()` and `gdk_wayland_popup_hide_surface()`
     currently hardcode `gdk_display_get_default_seat()` instead of selecting
     the seat with the latest implicit grab serial and ungrabbing
     `popup->grab_input_seat`.
   - `gdk_wayland_toplevel_titlebar_gesture()` similarly hardcodes the default
     seat and its (potentially stale) serial.
   - Both fixes are prepared as independent, minimal patches (~30 LOC each,
     no API/ABI changes), compile cleanly with 0 warnings against GTK4 `main`,
     and are filed with attached patches on GNOME GitLab:
     - https://gitlab.gnome.org/GNOME/gtk/-/work_items/8652
     - https://gitlab.gnome.org/GNOME/gtk/-/work_items/8653
     - https://github.com/alexandra-seredkina/duopointer/tree/main/patches/gtk4

2. Qt 6 (`qtbase/src/plugins/platforms/wayland/`):
   - `QWaylandDisplay` already tracks multiple `QWaylandInputDevice` instances
     (`mInputDevices`), and `QWaylandInputDevice` registers per-seat touch and
     touchpad `QPointingDevice`s, but `wl_seat::capability_pointer` does not yet
     register a dedicated mouse `QPointingDevice` per `mSeatName`.

3. Browsers (Firefox & Chromium):
   - W3C Pointer Events already supports multiple simultaneous pointers with
     distinct `pointerId`s, and unmodified Chromium works with 4+ concurrent
     pointers when routed through `wl_touch`.
   - For native `pointerType: "mouse"` multi-seat support (preserving hover,
     right-click, and wheel), Firefox's GTK backend currently stamps a single
     `pointerId`, and Chromium's `ui/ozone/platform/wayland/` stores a single
     `std::unique_ptr<WaylandSeat> seat_` in `WaylandConnection`.

Questions for the community to align before submitting the full patch series:

1. Multi-window activation (`xdg_toplevel.state.activated`):
   In a multi-seat session where Seat A interacts with Window 1 and Seat B
   simultaneously interacts with Window 2, is keeping both toplevels in the
   `activated` state the expected compositor convention, or should activation
   remain per-seat / be clarified in `xdg-shell`?

2. Implicit grabs and popups across seats:
   For GTK4/Qt6, selecting the seat with the most recent implicit grab serial
   fixes secondary-seat popups without API changes. Are there edge cases with
   compositors that maintain independent serial counters per `wl_seat` rather
   than per `wl_display` connection?

3. Standardizing dynamic virtual seats for collaborative / agentic workflows:
   `ext-transient-seat-v1` + `zwlr_virtual_pointer_v1` / `zwp_virtual_keyboard_v1`
   already cover most of what is needed. Is there ongoing work toward a
   standardized Wayland protocol for virtual pointer/keyboard creation bound to
   a transient seat?

Any feedback on these points — or pointers to existing multi-seat tracking
issues — would be greatly appreciated so we can keep our upstream patches
aligned with everyone's expectations.

Best regards,
Aleksandra Seredkina
https://github.com/alexandra-seredkina/duopointer
