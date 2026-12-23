# Firefox Bugzilla Proposal — Per-GdkDevice W3C PointerEvent `pointerId` on GTK/Wayland

**Target:** `https://bugzilla.mozilla.org` (Product: Core, Component: Widget: Gtk)  
**Spec reference:** W3C Pointer Events Level 3 (`PointerEvent.pointerId` — unique identifier per active pointing device)  
**Tracking:** https://github.com/alexandra-seredkina/duopointer

## Problem
On multi-seat Wayland compositors (Weston, Sway, DuoPointer), GTK delivers pointer events from distinct `GdkDevice*` / `GdkSeat*` instances. In `widget/gtk/nsWindow.cpp`, Firefox currently leaves mouse events with the default single `pointerId` (while `FetchAndAdjustPenData()` sets `aGeckoEvent.pointerId = 1` for pen/stylus input). As a result, web applications using W3C `PointerEvent` cannot distinguish two simultaneous mouse pointers coming from two Wayland seats.

## Proposed Design (for discussion with `Widget: Gtk` and `DOM: UI Events`)

1. **Zero-leak `GdkDevice*` → `pointerId` mapping via GObject qdata (no static destructors):**
   * Instead of a static `nsTHashMap` (which would violate Gecko's static-destructor / XPCOM leak rules), attach the assigned ID directly to the `GdkDevice` using `g_object_get_qdata()` / `g_object_set_qdata()` with a `GQuark` (`GUINT_TO_POINTER(id)`).
   * When the device belongs to `gdk_display_get_default_seat(display)`, preserve the existing default `pointerId` so single-seat Linux behavior is 100% unchanged.
   * For secondary seats, assign a monotonic ID from a disjoint high range (e.g., `0x40000000u + counter`, avoiding collisions with XI2/Wayland touch sequence IDs and pen `pointerId = 1`).
   * Because the ID lives on the `GdkDevice` via GObject qdata, it is automatically freed when `GdkDevice` is finalized on `wl_seat` removal — zero manual cleanup and zero stale-pointer reuse.

2. **Full W3C Pointer Events lifecycle coverage in `widget/gtk/nsWindow.cpp`:**
   * Assign `event.pointerId` consistently across **all** mouse event paths:
     * `OnEnterNotifyEvent` (`eMouseEnterIntoWidget`)
     * `OnLeaveNotifyEvent` (`eMouseExitFromWidget`)
     * `OnMotionNotifyEvent` (`eMouseMove`)
     * `OnButtonPressEvent` (`eMouseDown`)
     * `OnButtonReleaseEvent` (`eMouseUp`)
   * Preserve `FetchAndAdjustPenData()` ordering so pen/stylus events keep their dedicated pen `pointerId` and are not overwritten.

3. **DOM / Privacy alignment (`dom/events/PointerEventHandler.cpp`):**
   * Verify `PointerEventHandler` active-pointer map and `isPrimary` semantics per W3C Pointer Events Level 3 when multiple `MOZ_SOURCE_MOUSE` `pointerId`s are active simultaneously.
   * Under `privacy.resistFingerprinting` (RFP), consider clamping secondary mouse `pointerId`s to the default `pointerId` to avoid exposing multi-seat hardware topology.

## Compatibility & Risk
* **Single-seat Linux desktops:** 100% unchanged.
* **Multi-seat Wayland desktops:** Enables W3C-compliant concurrent `PointerEvent` (`pointerType === "mouse"`) for multi-user collaboration, accessibility, and concurrent AI computer-use workflows.
