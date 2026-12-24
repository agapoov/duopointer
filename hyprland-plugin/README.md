# DuoPointer Hyprland Plugin

A native C++23 [Hyprland](https://hyprland.org/) plugin that brings DuoPointer's **multi-agent N-cursor** virtual input gateway and visual cursor overlay directly to Hyprland sessions.

## Features

- **Non-blocking Agent Input Gateway**: Listens on a local Unix domain socket (`/tmp/duopointer-hyprland.sock`, mode `0600`) using the same newline-delimited JSON protocol as the DuoPointer reference compositor.
- **N-Cursor Overlay State**: Tracks an arbitrary number of concurrent virtual agent cursors with custom RGB colors, name badges, button states, and fading motion trails (24-sample history).
- **Hyprland Compositor Integration**:
  - Hooks into Hyprland's Wayland event loop (`wl_event_loop_add_fd`) for zero-polling socket wakeups.
  - Registers dynamic render callbacks (`HyprlandAPI::registerCallbackDynamic`) to draw virtual cursors and trails with tight dirty-region damage tracking.
  - Routes virtual pointer motion, button, scroll, and keyboard events through Hyprland's seat / input manager.
  - Exposes `duopointer:clear` and `duopointer:status` dispatchers.
- **Zero External JSON Dependencies**: Uses a self-contained C++23 JSON parser/serializer so `hyprpm` builds require no extra third-party libraries beyond Hyprland's own headers.

## Installation

### Via `hyprpm`

```bash
hyprpm add https://github.com/alexandra-seredkina/duopointer
hyprpm enable duopointer
```

### Manual Build (Make)

Requires Hyprland development headers (`pkg-config --exists hyprland`):

```bash
cd hyprland-plugin
make all
hyprctl plugin load "$PWD/duopointer.so"
```

### Manual Build (CMake)

```bash
cd hyprland-plugin
cmake -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build
hyprctl plugin load "$PWD/build/duopointer.so"
```

## Configuration

Add optional settings to your `hyprland.conf`:

```ini
plugin {
    duopointer {
        socket_path = /tmp/duopointer-hyprland.sock
        show_trails = true
        show_badges = true
        cursor_scale = 1.0
    }
}
```

### Dispatchers

```ini
# Remove all active virtual agent cursors
bind = SUPER SHIFT, X, duopointer:clear

# Log active cursor count and socket path
bind = SUPER SHIFT, S, duopointer:status
```

## Agent Input Gateway Protocol

Connect to `/tmp/duopointer-hyprland.sock` and send newline-delimited JSON commands. Every command receives a JSON reply (`{"ok":true,"message":"accepted"}` or `{"ok":false,"message":"..."}`).

| Command | Example JSON |
| --- | --- |
| `create_agent` | `{"cmd":"create_agent","id":1,"name":"AI 01","color":"#3b82f6","x":200,"y":200}` |
| `remove_agent` | `{"cmd":"remove_agent","id":1}` |
| `move` | `{"cmd":"move","id":1,"x":640,"y":420}` |
| `button` | `{"cmd":"button","id":1,"button":"left","pressed":true}` |
| `scroll` | `{"cmd":"scroll","id":1,"dx":0,"dy":-15}` |
| `key` | `{"cmd":"key","id":1,"keycode":28,"pressed":true}` |
| `list_state` | `{"cmd":"list_state"}` |

Quick smoke test from the shell (when the plugin is loaded):

```bash
printf '{"cmd":"create_agent","id":1,"name":"AI 01","color":"#10b981","x":300,"y":300}\n' \
  | socat - UNIX-CONNECT:/tmp/duopointer-hyprland.sock
```

## Running Standalone Unit Tests

The gateway parser, non-blocking Unix socket server, and cursor overlay state manager are decoupled from Hyprland headers and can be compiled and tested on any Linux machine with `g++` (C++23):

```bash
cd hyprland-plugin
make test
```

Or with CMake (without requiring Hyprland headers):

```bash
cmake -B build -DDUOPOINTER_BUILD_PLUGIN=OFF -DDUOPOINTER_BUILD_TESTS=ON
cmake --build build
ctest --test-dir build --output-on-failure
```
