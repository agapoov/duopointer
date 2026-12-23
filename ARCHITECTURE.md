# DuoPointer Architecture

End-to-end 4-layer architecture for concurrent **N-pointer / N-seat** input on Linux (Wayland) — supporting multiple physical pointing devices and parallel AI computer-use agents alongside a human user.

---

## 1. Input Flow Overview

```mermaid
flowchart TD
    M1["Human (Mouse / Touchpad)"] --> LI["libinput / DRM / Nested Host"]
    AI1["AI Agent 01 (Virtual Seat API)"] --> IPC["Agent Input Gateway (Unix Socket / Virtual Seat)"]
    AI2["AI Agent 02..N (Virtual Seat API)"] --> IPC

    LI --> COMP["DuoPointer Wayland Compositor"]
    IPC --> COMP

    subgraph COMP_INT["Compositor Internals"]
        ROUTER["N-Pointer Router & Multi-Focus Manager"]
        VSEAT["Per-Client Virtual wl_seat / --seats N"]
        TOUCH["Hybrid Pointer-to-Touch Translator (N ids)"]
        CURSOR["Multi-Cursor Renderer (Colors + Badges + Trails)"]
    end

    COMP --> ROUTER
    ROUTER -->|"Cursors in different windows"| VSEAT
    ROUTER -->|"N cursors in same window (legacy client)"| TOUCH
    ROUTER -->|"N cursors in same window (multi-seat client)"| VSEAT
    ROUTER --> CURSOR

    VSEAT -->|"Virtual wl_seat A (activated)"| WIN1["Window A (GTK4 / Qt6)"]
    VSEAT -->|"Virtual wl_seat B (activated)"| WIN2["Window B (Firefox / Chromium)"]
    TOUCH -->|"wl_touch id=0..N"| WIN2
```

---

## 2. Four Layers

### Layer 1: Wayland Compositor Core (`compositor/`)
* Pure Rust (`wayland-server` + `winit` + `softbuffer`) for nested development and reproducible testbeds.
* Dynamic `N`-cursor tracking (`AgentCursor` keyed by `id`), colored arrow pointers, agent ID badges (`AI 01`–`AI N`, `Human`), and fading motion trails.
* **Agent Input Gateway** (`/tmp/duopointer-gateway.sock`): newline-delimited JSON API (`create_agent`, `remove_agent`, `move`, `button`, `scroll`, `key`, `screenshot`, `record`).

### Layer 2: Input Routing & Compatibility
1. **Inter-Window Parallelism:**
   * Per-client virtual `wl_seat` isolation (or `--seats N` for native multi-seat testing).
   * Concurrent `xdg_toplevel.state.activated` across windows so interacting in Window B never steals activation or closes menus in Window A.
   * Keyboard focus (`wl_keyboard.enter/leave`) routes to the last-clicked window without deactivating other windows.
2. **Intra-Window Parallelism:**
   * `virtual-seat-hybrid` (default): translates concurrent multi-cursor presses inside the same window into `wl_touch` (`id=0..N`), unlocking immediate multi-pointer support in unmodified browsers and canvas apps.
   * `native-multiseat`: exposes multiple `wl_seat` globals for patched GTK4/Qt6 toolkits.

### Layer 3: Upstream Toolkit Fixes (`patches/gtk4/`, `patches/qt6/`)
* **GTK 4 (`gdk/wayland/`):** shared `gdk_wayland_display_get_last_implicit_grab_seat()` helper, weak-pointer tracking (`g_set_weak_pointer`/`g_clear_weak_pointer` + `dispose`) for `popup->grab_input_seat`, nested popup parent seat preservation, and multi-seat titlebar gestures.
* **Qt 6 (`qtbase/src/plugins/platforms/wayland/`):** per-seat mouse `QPointingDevice` registration, hot-unplug cleanup, `seat_name()` ordering fix, and direct `pointerDevice()` accessor.

### Layer 4: Browser Integration (`patches/firefox/`, `browser/`)
* **Unmodified browsers today:** `wl_touch` hybrid mode already delivers 6+ simultaneous W3C `PointerEvent` streams in unmodified Chromium.
* **Upstream native mouse `pointerId`:** aligning Firefox (`widget/gtk/nsWindow.cpp` via GObject qdata) and Chromium (`ui/ozone/platform/wayland/` multi-seat refactor) with W3C Pointer Events Level 3.
