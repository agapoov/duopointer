# Chromium Issue Tracker Proposal — Multi-Seat `wl_seat` & W3C PointerEvent `pointerId` in Ozone/Wayland

**Target:** `https://issues.chromium.org` (Component: `Internals>Ozone` / `Blink>Input`)  
**Spec reference:** Wayland core `wl_seat` (multi-seat) + W3C Pointer Events Level 3 (`PointerEvent.pointerId` per active pointing device)  
**Context:** https://github.com/alexandra-seredkina/duopointer | GTK 4 MR: https://gitlab.gnome.org/GNOME/gtk/-/merge_requests/10891 | Firefox: https://bugzilla.mozilla.org/show_bug.cgi?id=2109586

## Problem
On Wayland compositors exposing multiple `wl_seat` globals (e.g., Weston multi-seat, Sway multi-seat, remote collaboration via `ext-transient-seat-v1`, or concurrent AI computer-use compositors), Ozone/Wayland currently drops all seats after the first:

1. `ui/ozone/platform/wayland/host/wayland_seat.cc` (`WaylandSeat::Instantiate`) guards `if (connection->seat_ || ...)` and ignores additional `wl_seat` globals, because `WaylandConnection` stores a single `std::unique_ptr<WaylandSeat> seat_;`.
2. `ui/ozone/platform/wayland/host/wayland_window_manager.h/.cc` tracks a single global pointer-focused window (`GetCurrentPointerFocusedWindow()`), and `WaylandEventSource` tracks a single `pointer_location_` and `pointer_flags_` bitmask.
3. Downstream in Blink, `third_party/blink/renderer/core/events/pointer_event_factory.cc` hardcodes `PointerEventFactory::kMouseId = 1` for `WebPointerProperties::PointerType::kMouse` (and `PointerEventManager` / `MouseEventManager` assume a single mouse pointer ID).

Note: Unmodified Chromium (`--ozone-platform=wayland`) already handles 6–16 concurrent `PointerEvent` streams cleanly when routed through `wl_touch`, confirming multi-touch/PointerEvent delivery works well; the gap is specifically native `pointerType: "mouse"` multi-seat support (preserving independent hover, right-click, and wheel).

## Proposed Incremental CL Series (each CL includes its own unit tests)

1. **CL #1 (Ozone/Wayland — Multi-seat plumbing, no behavior change on single-seat):**
   * Replace `std::unique_ptr<WaylandSeat> seat_;` in `WaylandConnection` with `std::vector<std::unique_ptr<WaylandSeat>> seats_;` and update `WaylandSeat::Instantiate()` to accept multiple seats and handle `wl_registry.global_remove` per seat global ID.
   * Keep `WaylandSeat* seat() const` returning the primary seat (`seats_.front().get()`) so primary-seat-bound globals (`data_device_manager_`, `primary_selection_device_manager_`, `WaylandSerialTracker`, text-input) retain identical single-seat behavior.
   * Include unit tests in `wayland_connection_unittest.cc` / `wayland_seat_unittest.cc` for multiple seats and hot-unplug removal.

2. **CL #2 (Ozone/Wayland — Per-seat pointer focus, flags & `PointerDetails::id`):**
   * Key `pointer_location_`, `pointer_flags_`, and `WaylandWindowManager` pointer focus per `WaylandSeat` (preventing concurrent multi-window enter/leave/hover corruption).
   * Plumb `ui::PointerDetails::id` (`ui::kPointerIdMouse` for the primary seat, distinct `PointerId`s for secondary seats) into `ui::MouseEvent`.
   * Include multi-seat motion/button/focus/hot-unplug tests in `wayland_pointer_unittest.cc`.

3. **CL #3 (Blink — Opt-in / secondary mouse `pointerId` propagation):**
   * Plumb secondary `ui::PointerDetails::id` through `ui/events/blink/web_input_event.cc` (`MakeWebMouseEvent`) and relax `PointerEventFactory::kMouseId = 1` for non-primary mouse `PointerId`s (keeping `kMouseId = 1` for the primary mouse for 100% web-compat), plus audit `PointerEventManager` / `MouseEventManager` active-pointer maps.

## Questions for `Internals>Ozone` / `Blink>Input` Maintainers
1. Is the 3-CL split above (`WaylandConnection::seats_` → per-seat `WaylandEventSource`/`WaylandWindowManager` → Blink `PointerEventFactory`) the preferred upstream direction?
2. Are there known web-compat or `MouseEventManager` invariants around `PointerEventFactory::kMouseId = 1` that would require gating secondary mouse `pointerId`s behind a `RuntimeEnabledFeature` first?
