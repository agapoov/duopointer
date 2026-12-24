# Linux Window Manager & Compositor Multi-Pointer Matrix

Technical audit and upstream roadmap for **N-cursor / multi-seat input** (multiple physical pointing devices and concurrent AI computer-use agents) across the major Linux desktop environments and Wayland compositors.

---

## 1. Capability Comparison Matrix

| Desktop / Compositor | Display Stack | Multi-Cursor Today | Dynamic / Virtual Seats | Concurrent Multi-Window Focus | Intra-Window Multi-Pointer | Recommended Path |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **XFCE (Xfwm4)** | X11 (XInput 2 MPX) | **Yes** (hardware mice via `xinput`) | Partial (`XTEST` is single-core; `uinput` + MPX) | No (EWMH `_NET_ACTIVE_WINDOW` is single XID) | Partial (XI2-aware apps only) | Immediate use via [tools/xfce-mpx/](../tools/xfce-mpx/README.md); Wayland long-term |
| **Hyprland** | Wayland (Aquamarine) | **Plugin** (`hyprland-plugin/`) | **Yes** (Unix socket gateway in plugin) | Partial (plugin overlay / virtual dispatch; core `CSeatManager` is single-seat) | Via plugin / hybrid touch | Install `hyprland-plugin/` via `hyprpm`; upstream multi-seat `CSeatManager` |
| **Sway / wlroots** | Wayland (`wlroots`) | **Yes** (native `seat` blocks) | **Yes** (`ext-transient-seat-v1` + `zwlr_virtual_pointer_v1`) | Partial (edge cases in `xdg_toplevel.activated` & popups) | Native (`wl_seat`) for patched toolkits; D&D gaps | Atomic `wlroots` / Sway bugfixes (multi-focus, `wlr_drag`, pointer constraints) |
| **KDE KWin** | Wayland (`SeatInterface`) | **No** (single `waylandServer()->seat()`) | Partial (`RemoteDesktop` portal / `libei`, single seat) | No (single `Workspace::activeWindow()`) | No | Decouple singleton `SeatInterface` + `ext-transient-seat-v1` over `libei` |
| **GNOME Mutter** | Wayland (`ClutterSeat`) | **No** (single `MetaWaylandSeat`) | Partial (`RemoteDesktop` portal / `libei`, single seat) | No (single `MetaDisplay::focus_window`) | No (GTK4 fixes already in [gtk!10891](https://gitlab.gnome.org/GNOME/gtk/-/merge_requests/10891)) | Multi-seat `MetaWaylandSeat` + `ext-transient-seat-v1` + `libei` isolation |
| **DuoPointer Compositor** | Wayland (`wayland-server` / Rust) | **Yes** (N cursors + badges + trails) | **Yes** (`/tmp/duopointer-gateway.sock`) | **Yes** (concurrent `xdg_toplevel.activated`) | **Yes** (`wl_touch` hybrid + native multi-`wl_seat`) | Reference testbed & nested/standalone multi-agent runtime |

---

## 2. Per-Compositor Technical Audit & Upstream Roadmap

### 2.1 XFCE / X11 (Xfwm4 + XInput 2 MPX)

**Current architecture:**
X.Org's XInput 2.0+ extension includes native **Multi-Pointer X (MPX)** via `XIChangeHierarchy` (`xinput create-master`, `xinput reattach`, `xinput remove-master`). Each master pair (`master pointer` + `master keyboard`) renders an independent hardware cursor on screen.

**What works today:**
* Two or more physical pointing devices (e.g., laptop touchpad + USB/wireless mouse) work immediately on XFCE/X11 using [tools/xfce-mpx/duopointer-x11-mpx.sh](../tools/xfce-mpx/duopointer-x11-mpx.sh) with safe single-command teardown.

**Concrete limitations:**
1. **Single active window:** Xfwm4 follows EWMH `_NET_ACTIVE_WINDOW` (a single window ID on the root window). Clicking Window B with Master 2 still shifts active state and keyboard focus away from Window A.
2. **Legacy core grabs:** Toolkits and popup menus that issue core X11 `XGrabPointer` / `XGrabKeyboard` calls can block or stall secondary master pointers until the grab releases.
3. **Maintenance-mode stack:** X.Org server is in maintenance mode, and XFCE 4.20+ is actively transitioning toward Wayland (`labwc` / `wayfire` / `xfwm4` Wayland work).

**Roadmap:**
* Maintain `tools/xfce-mpx/` as a zero-friction, safe utility for existing XFCE X11 users.
* Do not invest in deep Xfwm4/X11 patches; channel upstream compositor investment into `wlroots`/LabWC (XFCE's Wayland trajectory) and the Wayland ecosystem below.

---

### 2.2 Hyprland (Plugin API + `hyprpm`)

**Current architecture:**
Hyprland is a C++23 Wayland compositor built on Aquamarine with an official dynamic plugin system (`HyprlandAPI::registerCallbackDynamic`, `PLUGIN_INIT` / `PLUGIN_EXIT`) and first-party plugin manager (`hyprpm`).

**What works today:**
* DuoPointer provides an idiomatic C++23 Hyprland plugin in [`hyprland-plugin/`](../hyprland-plugin/) installable via:
  ```bash
  hyprpm add https://github.com/alexandra-seredkina/duopointer
  hyprpm enable duopointer
  ```
* Exposes a non-blocking Unix socket Agent Input Gateway (`/tmp/duopointer-hyprland.sock`) compatible with the DuoPointer JSON protocol (`create_agent`, `remove_agent`, `move`, `button`, `scroll`, `key`), rendering N colored virtual cursors with agent badges and trails.

**Concrete limitations:**
1. **Single core seat:** Hyprland's `CSeatManager` (`src/managers/SeatManager.hpp`) manages a single `wl_seat` global (`m_sSeat`) and single pointer/keyboard focus state (`m_pLastWindow`).
2. **Client-visible multi-seat:** Because core Hyprland advertises one `wl_seat`, native multi-seat clients (patched GTK4/Qt6) cannot bind separate `wl_seat` globals without upstream `CSeatManager` refactoring.

**Upstream path:**
1. **Short term:** Ship and maintain `hyprland-plugin/` via `hyprpm` so Hyprland users get immediate multi-agent visual cursors and socket-driven automation.
2. **Medium term:** Propose a minimal multi-seat / `ext-transient-seat-v1` RFC in `hyprwm/Hyprland` to allow `CSeatManager` to host secondary virtual seats cleanly alongside the primary human seat.

---

### 2.3 Sway / wlroots (`seat` Config + `ext-transient-seat-v1`)

**Current architecture:**
`wlroots` has the most mature native multi-seat foundation in the Wayland ecosystem:
* `wlr_seat` is non-singleton by design; Sway exposes static and dynamic seat rules (`seat <name> attach <device>`, `seat <name> fallback`, `seat <name> cursor`).
* `wlroots` implements **`ext-transient-seat-v1`** (`wlr_transient_seat_v1`), allowing privileged clients (remote desktop servers, AI agent brokers) to request ephemeral `wl_seat` globals on demand.
* `zwlr_virtual_pointer_v1` and `zwp_virtual_keyboard_v1` can bind directly to a specific `wl_seat`.

**Concrete wlroots / Sway gaps:**
1. **Multi-window activation (`xdg_toplevel.state.activated`):** Sway's `seat_set_focus()` and container focus logic still assume one "focused" workspace/container per output in several code paths. When Seat B clicks Window 2 while Seat A is typing or dragging in Window 1, Window 1 can lose `activated` state or dismiss open popups.
2. **Concurrent Drag-and-Drop (`wlr_drag` / `wl_data_device`):** While each `wlr_seat` owns a `wlr_drag` pointer, simultaneous drags across two seats expose race conditions in grab cancellation, `wl_data_offer` lifecycle, and cross-seat drop target validation.
3. **Pointer constraints & warping (`zwp_pointer_constraints_v1`):** Confining or locking a pointer on Seat A can interfere with cursor warping or focus transitions on Seat B in `wlr_pointer_constraints_v1` consumers.
4. **Protocol standardization:** `zwlr_virtual_pointer_v1` is a `wlr`-namespaced protocol rather than a cross-compositor `wayland-protocols` standard paired with `ext-transient-seat-v1`.

**Upstream path:**
* Submit small, atomic bugfixes to `gitlab.freedesktop.org/wlroots/wlroots` and `swaywm/sway`:
  1. Ensure `xdg_toplevel` remains `activated` as long as *any* seat holds focus on it (reference-counted per-toplevel seat focus set).
  2. Add regression tests for concurrent two-seat `wlr_drag` sessions.
  3. Align multi-seat activation semantics via [RFC-wayland-devel.md](../RFC-wayland-devel.md).

---

### 2.4 KDE KWin (Wayland `SeatInterface`)

**Current architecture:**
KWin's Wayland server (`src/wayland/seat.h`, `KWin::SeatInterface`) and input pipeline (`InputRedirection`, `PointerInputRedirection`, `KeyboardInputRedirection`) are wired around a **single global seat** (`waylandServer()->seat()`).

**Current status:**
* No native multi-cursor or multi-`wl_seat` support.
* Virtual input (via XDG Desktop Portal `RemoteDesktop` + `libei` / `EisBackend`) injects events into the single primary seat, stealing the human user's cursor and window focus.
* `ext-transient-seat-v1` is not yet implemented.

**Concrete gaps:**
1. **Singleton seat coupling:** `waylandServer()->seat()` is called across pointer/keyboard redirection, clipboard/D&D (`DataControlDevice`, `DataDeviceInterface`), and input method integration.
2. **Single active window:** `Workspace::activeWindow()` and `Window::setActive(bool)` assume a single active toplevel globally rather than tracking active windows per seat.

**Upstream path:**
* **Phase 1 (Non-breaking foundation):** Introduce a seat list in `WaylandServer` (preserving `seat()` as the default primary seat) and implement `ext-transient-seat-v1` backed by KWin's existing `EisBackend` (`libei`), giving each remote/agent EIS context its own isolated `SeatInterface` and cursor sprite.
* **Phase 2 (Multi-seat focus):** Track a per-seat focused window in `Workspace` so a secondary/transient seat keeps its target window `activated` without stealing `activeWindow()` from the primary human seat.
* **Upstream venue:** `invent.kde.org/plasma/kwin` and `kwin@kde.org`, coordinated with Qt 6's per-seat `QPointingDevice` patches ([patches/qt6/](../patches/qt6/GERRIT-0001-description.md)).

---

### 2.5 GNOME Mutter (`ClutterSeat` / `wayland-multi-cursor`)

**Current architecture:**
Mutter wraps libinput devices in `MetaSeatNative` (implementing `ClutterSeat` in `src/backends/native/`) and exposes a **single `MetaWaylandSeat`** on `MetaWaylandCompositor` (`src/wayland/meta-wayland-seat.c`). Remote/virtual input is handled via `MetaWaylandEi` (`libei`) through the XDG Desktop Portal.

**Current status:**
* No native multi-cursor / multi-`wl_seat` support in mainline Mutter.
* Historical GNOME discussions (`wayland-multi-cursor` / multi-seat remote desktop) identified the single-seat assumption in `MetaWaylandCompositor` and `MetaDisplay` as the primary blocker.
* GTK 4's Wayland backend (`gdk/wayland/`) already has `GdkSeat` infrastructure; DuoPointer's atomic multi-seat popup & titlebar fixes are already open upstream in [gtk!10891](https://gitlab.gnome.org/GNOME/gtk/-/merge_requests/10891) (fixing [#8652](https://gitlab.gnome.org/GNOME/gtk/-/work_items/8652) and [#8653](https://gitlab.gnome.org/GNOME/gtk/-/work_items/8653)).

**Concrete gaps:**
1. **Single `MetaWaylandSeat`:** `MetaWaylandCompositor->seat`, `MetaWaylandPointer`, `MetaWaylandKeyboard`, and `MetaWaylandDataDevice` all assume one compositor-wide seat.
2. **Single `MetaDisplay::focus_window`:** Window activation and keyboard focus are tracked via a single pointer on `MetaDisplay`.
3. **GNOME Shell modal grabs:** `Main.pushModal` and Shell overview/panel interactions assume a single cursor sprite and single input focus owner.

**Upstream path:**
* **Phase 1 (Already underway):** Land the atomic GTK 4 multi-seat fixes (`gtk!10891`) so GNOME apps handle secondary `wl_seat` grabs, popups, and titlebar gestures cleanly.
* **Phase 2 (Mutter virtual seats):** Propose `ext-transient-seat-v1` + multi-`MetaWaylandSeat` support scoped initially to `libei` / `RemoteDesktop` sessions (`gitlab.gnome.org/GNOME/mutter`), avoiding disruption to GNOME Shell's primary human seat while allowing isolated virtual cursors for remote collaboration and AI agents.

---

## 3. Cross-Desktop Convergence Strategy

Across all Wayland compositors, the cleanest upstream convergence rests on four existing building blocks rather than bespoke compositor forks:

1. **Core `wl_seat`** — Standard per-pointer/per-keyboard isolation already understood by Wayland clients.
2. **`ext-transient-seat-v1`** — Standard lifecycle for dynamically spawning and tearing down virtual seats (remote users, AI agents).
3. **`libei` / XDG RemoteDesktop Portal** — Sandboxed, permission-gated virtual input injection bound to a transient seat instead of hijacking the human's primary seat.
4. **Shared `xdg-shell` multi-seat activation convention** — Clarified via [RFC-wayland-devel.md](../RFC-wayland-devel.md): a toplevel remains `activated` while *any* seat holds focus on it, eliminating focus-stealing between human and agent/collaborator windows.
