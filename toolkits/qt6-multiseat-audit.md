# Qt 6 Wayland Multi-Seat Audit (`qtbase` `dev`)

Audit of Qt 6's Wayland client platform plugin (`qt/qtbase`, `src/plugins/platforms/wayland/`).

## Current State
* `QWaylandDisplay` (`qwaylanddisplay.cpp`) already tracks multiple `QWaylandInputDevice` instances (`mInputDevices`), one per `wl_seat`.
* `QWaylandWindow::handleMouse()` explicitly expects a per-seat pointing device (`QPointingDevice::primaryPointingDevice(inputDevice->seatname())`).

## Gaps & Patch Plan (`patches/qt6/0001-...patch`)
1. `QWaylandInputDevice::seat_capabilities()` registers `mTouchPadDevice` and `mTouchDevice` per `mSeatName`, but never registers a `DeviceType::Mouse` `QPointingDevice`.
2. Wayland does not guarantee `wl_seat.name` arrives before `wl_seat.capabilities` (and `wl_seat` v1 omits `name` entirely).
3. Fix: register `mPointerDevice` (`systemId = qint64(id())`) on `WL_SEAT_CAPABILITY_POINTER`, delete/unregister it when pointer capability is removed, update `seatName` in `seat_name()`, and expose `QWaylandInputDevice::pointerDevice()` directly for `handleMouse()` and `pointer_frame()`.
