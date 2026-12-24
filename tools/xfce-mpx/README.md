# DuoPointer X11 MPX Utility (XFCE / X11)

A lightweight, 1-command CLI wrapper around X11 **Multi-Pointer X (MPX / XInput 2)** for **XFCE** and other X11 desktops. It lets you split two physical pointing devices (for example, a laptop touchpad + an external USB/wireless mouse) into two independent on-screen cursors, and cleanly restores everything back to a single cursor with one command.

## Prerequisites

* An active X11 desktop session (XFCE, MATE, Cinnamon, i3, Openbox, etc.) with `XInputExtension` (XInput 2.0+, standard on X.Org).
* `xinput` CLI installed:
  * **Debian / Ubuntu / Kali:** `sudo apt install xinput`
  * **Fedora / RHEL:** `sudo dnf install xinput`
  * **Arch Linux:** `sudo pacman -S xorg-xinput`

> **Note:** `status` also includes a read-only `libXi.so.6` (`XIQueryDevice`) fallback so you can inspect your X11 pointer hierarchy even before installing `xinput`.

## Quick Start

```bash
# 1. Inspect current master/slave pointers and see recommended device IDs
./tools/xfce-mpx/duopointer-x11-mpx.sh status

# 2. Enable a second independent cursor (auto-selects a 2nd physical pointer)
./tools/xfce-mpx/duopointer-x11-mpx.sh enable

#    Or attach a specific slave pointer ID explicitly:
./tools/xfce-mpx/duopointer-x11-mpx.sh enable 13

# 3. Safely restore all pointers to Virtual core pointer and remove the 2nd master
./tools/xfce-mpx/duopointer-x11-mpx.sh disable
```

If a previous manual `xinput` command ever left a mouse stuck as a floating slave, recover it with:

```bash
./tools/xfce-mpx/duopointer-x11-mpx.sh disable --recover
```

## Safety Guarantees

1. **Never strands your primary cursor:** `enable` refuses to detach the last physical pointing device from `Virtual core pointer` (override only with `--force`).
2. **Rejects unsafe targets:** `enable` refuses master devices, keyboards, and `Virtual core XTEST pointer`.
3. **Belt-and-suspenders teardown:** `disable` explicitly reattaches every slave pointer and keyboard back to `Virtual core pointer` / `Virtual core keyboard` *before* calling `xinput remove-master ... AttachToMaster`, preventing orphaned floating devices.
4. **Idempotent:** Running `disable` when MPX is already off is a safe no-op.

## Known XFCE / X11 MPX Limitations

* **Single active window (`_NET_ACTIVE_WINDOW`):** Xfwm4 and the EWMH specification assume one active window at a time, so clicking a second window will still shift keyboard focus and window decorations.
* **Legacy X11 pointer grabs:** Older X11 apps and menus using core `XGrabPointer` may block or confuse the secondary cursor while a menu is open.
* **Wayland future:** For true concurrent multi-window activation, per-seat isolation, and parallel AI agent cursors, see [docs/wm-matrix.md](../../docs/wm-matrix.md) and the `duopointer-compositor` Wayland stack.

## Running Unit Tests

The test suite uses an isolated mock `xinput` and never modifies your live X11 session:

```bash
./tools/xfce-mpx/test_mpx.sh
```
