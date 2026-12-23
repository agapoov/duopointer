# DuoPointer Compositor (Rust)

Минималистичный Wayland-композитор с поддержкой **N независимых курсоров** (человек + произвольное количество ИИ-агентов), per-client виртуализацией `wl_seat`, одновременным фокусом окон (`activated`), гибридным переводом в `wl_touch` внутри одного окна и программным **Agent Input Gateway**.

## Сборка и запуск (Nested Mode)

```bash
cd compositor
cargo run -- --debug-dual-input
```

При запуске композитор выведет имя Wayland-сокета (`WAYLAND_DISPLAY=duopointer-0`) и путь к сокету Agent Gateway (`/tmp/duopointer-gateway.sock`).

## Запуск Wayland-приложений внутри композитора

```bash
WAYLAND_DISPLAY=duopointer-0 MOZ_ENABLE_WAYLAND=1 firefox ../tests/web-testbed/index.html
# или
WAYLAND_DISPLAY=duopointer-0 gtk4-demo
```

## Запуск демо роя ИИ-агентов (6 параллельных курсоров)

```bash
python3 ../tools/agent_swarm_demo.py 30
```
