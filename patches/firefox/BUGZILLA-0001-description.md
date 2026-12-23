# Firefox Bugzilla / Phabricator Proposal — Per-GdkDevice W3C PointerEvent `pointerId` on GTK/Wayland

**Target:** `https://bugzilla.mozilla.org` (Product: Core, Component: Widget: Gtk)  
**Spec reference:** W3C Pointer Events Level 3 (`PointerEvent.pointerId` — unique identifier per active pointing device)  
**Tracking:** https://github.com/alexandra-seredkina/duopointer

## Problem
On multi-seat Wayland compositors (Weston, Sway, DuoPointer), GTK delivers events from distinct `GdkDevice*` / `GdkSeat*` instances. However, in `widget/gtk/nsWindow.cpp`, Firefox currently leaves mouse events with the default single `pointerId` (and hardcodes `aGeckoEvent.pointerId = 1` in `FetchAndAdjustPenData()` at line 870). As a result, web applications using W3C `PointerEvent` cannot distinguish two simultaneous mouse pointers coming from two Wayland seats.

## Proposed Minimal Design (`widget/gtk/nsWindow.cpp`)
1. Add a small helper in `widget/gtk/nsWindow.cpp`:
   ```cpp
   static uint32_t GetPointerIdForGdkDevice(GdkDevice* aDevice) {
     if (!aDevice) {
       return 0;
     }
     GdkDisplay* display = gdk_device_get_display(aDevice);
     GdkSeat* defaultSeat = display ? gdk_display_get_default_seat(display) : nullptr;
     if (!defaultSeat || gdk_device_get_seat(aDevice) == defaultSeat) {
       // Preserve existing default pointerId for 100% single-seat compatibility.
       return 0;
     }
     static nsTHashMap<nsPtrHashKey<GdkDevice>, uint32_t> sDevicePointerIds;
     static uint32_t sNextPointerId = 100;
     return sDevicePointerIds.LookupOrInsertWith(aDevice, []() {
       return sNextPointerId++;
     });
   }
   ```
2. Call `event.pointerId = GetPointerIdForGdkDevice(gdk_event_get_device((GdkEvent*)aEvent));` in:
   * `nsWindow::OnMotionNotifyEvent()`
   * `nsWindow::OnButtonPressEvent()`
   * `nsWindow::OnButtonReleaseEvent()`
3. Remove `GdkDevice*` entries on `seat-removed` / device destruction to avoid stale pointer reuse.

## Compatibility & Risk
* **Single-seat Linux desktops:** 100% unchanged (`pointerId` remains identical to current behavior).
* **Multi-seat Wayland desktops:** Web applications listening to `pointerdown`/`pointermove`/`pointerup` immediately receive distinct `pointerId` values with `pointerType === "mouse"`, matching W3C Pointer Events Level 3.
