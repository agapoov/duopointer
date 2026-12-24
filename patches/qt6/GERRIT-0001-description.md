# Qt 6 Gerrit Patch #1 — `Wayland: Register and track a per-seat mouse QPointingDevice`

**Target:** `https://codereview.qt-project.org` (`qt/qtbase`, branch `dev`)  
**Upstream Bug:** [`QTBUG-154103`](https://qt-project.atlassian.net/browse/QTBUG-154103) (patch attached, assigned to Qt Graphics Team)  
**Patch file:** `patches/qt6/0001-Wayland-Register-and-track-a-per-seat-mouse-QPointin.patch`  
**Tracking:** Part of the DuoPointer cross-ecosystem Wayland multi-seat effort (`https://github.com/alexandra-seredkina/duopointer`)

## Problem

`QWaylandWindow::handleMouse()` explicitly comments:

```cpp
// There's currently no way to get info about the actual hardware device in use.
// At least we get the correct seat.
const QPointingDevice *device = QPointingDevice::primaryPointingDevice(inputDevice->seatname());
```

Similarly, `QWaylandInputDevice::Pointer::flushFrameEvent()` resolves `QPointingDevice::primaryPointingDevice(mParent->seatname())` when reporting a release event after window destruction.

However, `QWaylandInputDevice::seat_capabilities()` only creates and registers `mTouchPadDevice` (`DeviceType::TouchPad`) and `mTouchDevice` (`DeviceType::TouchScreen`), never registering a `DeviceType::Mouse` `QPointingDevice` per `wl_seat`. In addition, the Wayland protocol does not guarantee that `wl_seat.name` arrives before `wl_seat.capabilities` (and `wl_seat` v1 compositors omit `wl_seat.name` altogether). As a result, multi-seat Wayland sessions cannot reliably associate pointer events with a per-seat mouse `QPointingDevice`.

## Solution

The patch (`0001-Wayland-Register-and-track-a-per-seat-mouse-QPointin.patch`) touches three files in `src/plugins/platforms/wayland/` (`qwaylandinputdevice.cpp`, `qwaylandinputdevice_p.h`, `qwaylandwindow.cpp`):

1. **Per-seat mouse registration & safe hot-unplug:** When `WL_SEAT_CAPABILITY_POINTER` is advertised in `QWaylandInputDevice::seat_capabilities()`, register a dedicated `QPointingDevice` (`DeviceType::Mouse`, `PointerType::Generic`, `systemId = qint64(wl_proxy_get_id(reinterpret_cast<wl_proxy *>(object())))`, `seatName = mSeatName`, parented to `this`) via `QWindowSystemInterface::registerInputDevice()`. When pointer capability is removed, clear `mPointerDevice` and schedule destruction via `deleteLater()` so asynchronously queued WSI mouse events cannot hit a use-after-free.
2. **Protocol ordering resilience (`seat_name`):** Update `QInputDevicePrivate::get(...)->seatName` on `mPointerDevice`, `mTouchPadDevice`, and `mTouchDevice` inside `QWaylandInputDevice::seat_name()` in case `wl_seat.capabilities` arrived before `wl_seat.name`.
3. **Direct seat pointer lookup:** Expose `const QPointingDevice *QWaylandInputDevice::pointerDevice() const` and use it directly in `QWaylandWindow::handleMouse()` and `QWaylandInputDevice::Pointer::flushFrameEvent()` (falling back to `QPointingDevice::primaryPointingDevice(seatname)` if null).

## Compatibility

* Zero public API/ABI changes (`qwaylandinputdevice_p.h` is a private header).
* Single-seat sessions continue to resolve a single mouse `QPointingDevice` cleanly, with `primaryPointingDevice(seatname)` preserved as a fallback.

## Verified Build Results

Verified in a clean, isolated Docker container (`fedora:rawhide`, GCC 16.2.1, CMake + Ninja) using [`toolkits/verify-qt6-patch.sh`](../../toolkits/verify-qt6-patch.sh) against upstream `qt/qtbase` `dev`:

* **Patch check & apply:** `git apply --check` and `git apply` succeeded cleanly with 0 fuzz / 0 rejections.
* **Targets built:** `WaylandClient` (`lib/libQt6WaylandClient.so.6.14.0`) and `QWaylandIntegrationPlugin` (`plugins/platforms/libqwayland.so`) — 803/803 Ninja build steps completed.
* **Diagnostics:** **0 errors, 0 warnings** across all `qwayland*` translation units (`qwaylandinputdevice.cpp`, `qwaylandwindow.cpp`, and the rest of `WaylandClient` / `QWaylandIntegrationPlugin`).

To reproduce locally without modifying host libraries:

```bash
./toolkits/verify-qt6-patch.sh
```

## Upstream Submission Instructions (`bugreports.qt.io` & Qt Gerrit)

### 1. File a Qt Bug Report (`bugreports.qt.io`)

1. Sign in to <https://bugreports.qt.io> and create a new **Bug** under project **Qt (`QTBUG`)**, component **QPA: Wayland**.
2. Summary: `Wayland: Register and track a per-seat mouse QPointingDevice`
3. Include the Problem & Solution summary above and note the multi-seat Wayland scenario (multiple `wl_seat` globals with pointer capability and `wl_seat.capabilities` arriving before `wl_seat.name`).
4. Note the created issue key (e.g., `QTBUG-XXXXXX`).

### 2. Submit to Qt Gerrit (`codereview.qt-project.org`)

Prerequisites: a Qt Account with the Qt Contributor License Agreement (CLA) accepted and an SSH key registered in Gerrit (`https://codereview.qt-project.org/settings/#SSHKeys`).

```bash
# 1. Clone qtbase (dev branch) and install Gerrit's commit-msg hook for Change-Id
git clone https://code.qt.io/qt/qtbase.git
cd qtbase
git checkout dev
curl -Lo .git/hooks/commit-msg https://codereview.qt-project.org/tools/hooks/commit-msg
chmod +x .git/hooks/commit-msg

# 2. Apply the patch on a clean topic branch
git checkout -b wayland-per-seat-mouse-device
git am /path/to/duopointer/patches/qt6/0001-Wayland-Register-and-track-a-per-seat-mouse-QPointin.patch

# 3. Amend the commit message to add Task-number (optional) and trigger the Change-Id hook
#    Add: Task-number: QTBUG-XXXXXX
git commit --amend

# 4. Add Gerrit remote and push for review on dev
git remote add gerrit ssh://<your-gerrit-username>@codereview.qt-project.org:29418/qt/qtbase.git
git push gerrit HEAD:refs/for/dev
```

Once pushed, add Qt Wayland QPA maintainers as reviewers in Gerrit and verify the Coin CI run passes across Linux/Wayland configurations.
