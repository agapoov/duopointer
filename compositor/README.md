# DuoPointer Compositor (Rust)

Minimalist N-cursor Wayland compositor with per-client `wl_seat` virtualization, `--seats N` native multi-seat mode, concurrent `xdg_toplevel.activated` focus, hybrid `wl_touch` translation, keyboard/scroll routing, and a JSON **Agent Input Gateway**.

## Build & Run (Nested Mode)

```bash
cd compositor
cargo run -- --debug-dual-input
# Native multi-seat mode (e.g., 2 wl_seat globals for testing patched GTK4/Qt6):
cargo run -- --seats 2 --debug-dual-input
# Custom initial window size (e.g., full-width Chromium):
cargo run -- --win-size 1230x630
```

## Run Wayland Clients Inside DuoPointer

```bash
WAYLAND_DISPLAY=duopointer-0 ./target/debug/demo_window "Window A" &
WAYLAND_DISPLAY=duopointer-0 ./target/debug/demo_window "Window B" &
# Or unmodified Chromium:
WAYLAND_DISPLAY=duopointer-0 chromium --ozone-platform=wayland --disable-gpu ../tests/web-testbed/index.html
```

## Spawn AI Agent Cursors

```bash
python3 ../tools/agent_swarm_demo.py 30
```
