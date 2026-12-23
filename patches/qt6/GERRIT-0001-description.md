# Qt 6 Gerrit Patch #1 Draft — `Wayland: Register a per-seat mouse QPointingDevice on pointer capability`

**Target:** `https://codereview.qt-project.org` (`qt/qtbase`, branch `dev`)  
**Patch file:** `0001-wayland-Register-per-seat-mouse-QPointingDevice.patch`  
**Tracking:** Part of DuoPointer cross-ecosystem Wayland multi-seat effort (https://github.com/alexandra-seredkina/duopointer)

## Problem
`QWaylandWindow::handleMouse()` explicitly comments:
```cpp
// There's currently no way to get info about the actual hardware device in use.
// At least we get the correct seat.
const QPointingDevice *device = QPointingDevice::primaryPointingDevice(inputDevice->seatname());
```
Yet `QWaylandInputDevice::seat_capabilities()` only creates and registers `mTouchPadDevice` and `mTouchDevice` for `mSeatName`, never registering a `DeviceType::Mouse` `QPointingDevice`. In multi-seat Wayland sessions, `primaryPointingDevice(seatName)` therefore cannot resolve a per-seat mouse device.

## Solution
Register a `QPointingDevice` (`DeviceType::Mouse`, `PointerType::Generic`, `seatName = mSeatName`) in `QWaylandInputDevice::seat_capabilities()` when `WL_SEAT_CAPABILITY_POINTER` is advertised.

## Compatibility
* Zero public API/ABI changes.
* Single-seat setups continue to resolve the single mouse device cleanly.
