# Browser Wayland Multi-Seat Audit (Firefox & Chromium)

Goal: align browser Wayland backends with **W3C Pointer Events Level 3** (distinct `pointerId` values for concurrent `pointerType: "mouse"` pointers across multiple `wl_seat`s).

## 1. Firefox (`mozilla/gecko-dev`, `widget/gtk/nsWindow.cpp`)
* GTK already delivers distinct `GdkDevice*` / `GdkSeat*` instances per `wl_seat`, but `nsWindow.cpp` leaves mouse events with the default single `pointerId` (while `FetchAndAdjustPenData()` sets `pointerId = 1` for pen/stylus).
* **Proposal (`patches/firefox/BUGZILLA-0001-description.md`):** attach per-`GdkDevice` IDs via GObject qdata (no static destructors, auto-cleaned on device finalize), keep default seat `pointerId` unchanged, use a disjoint high range for secondary seats, cover all 5 mouse handlers (`OnEnterNotifyEvent`..`OnButtonReleaseEvent`), and coordinate `isPrimary` / `privacy.resistFingerprinting` in `dom/events/PointerEventHandler.cpp`.

## 2. Chromium (`ui/ozone/platform/wayland/`)
* `WaylandConnection` (`wayland_connection.cc`) holds a single `std::unique_ptr<WaylandSeat> seat_`.
* `WaylandEventSource` (`wayland_event_source.cc`) holds a single `pointer_location_` without per-seat `PointerDetails`.
* **Atomic CL plan:** (1) refactor `seat_` → `seats_` in `WaylandConnection`; (2) track per-seat pointer state and `PointerDetails(EventPointerType::kMouse, seat_id)` in `WaylandEventSource`; (3) add multi-seat unit tests in `wayland_pointer_unittest.cc`.
