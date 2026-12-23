# Журнал проекта DuoPointer (LOGS.md)

Единый лог архитектурных решений, прогресса агентов, результатов тестов и передач задач (handoff).

## Формат записи

```markdown
### [YYYY-MM-DD HH:MM] <Агент> | <Task ID или Тип>
- **Контекст / Цель:** ...
- **Сделано:** ...
- **Решения / Находки:** ...
- **Передача (Handoff) / Блокеры:** ...
```

---

## Записи

### [2026-12-23 14:15] Coordinator | INIT
- **Контекст / Цель:** Инициализация проекта DuoPointer, проектирование архитектуры и системы координации агентов без написания кода.
- **Сделано:**
  - Создана структура проекта в `/home/meowness/Documents/my_projects/duopointer`.
  - Подготовлены базовые документы: `README.md`, `ARCHITECTURE.md`, `PLAN.md`, `TASKS.md`, `AGENTS.md`, `LOGS.md`.
  - Созданы индивидуальные профили сабагентов в `agents/`: `compositor-agent.md`, `toolkit-agent.md`, `browser-agent.md`, `qa-env-agent.md`.
- **Решения / Находки:**
  - Принята 4-слойная стратегия: сначала максимум совместимости на уровне Wayland-композитора (виртуализация `wl_seat` для разных окон + гибридный `wl_touch` внутри одного окна), затем точечные патчи тулкита (GTK4 или Qt6) и интеграция в браузер.
  - Зафиксировано правило безопасности: разработка только в nested-режиме и через `LD_LIBRARY_PATH` без модификации системных файлов.
- **Передача (Handoff) / Блокеры:**
  - Ожидается отмашка пользователя на старт Фазы 0 (`T0.1` — аудит окружения силами `qa-env`, и `T0.3`/`T0.4` — утверждение стека композитора, тулкита и браузера).

### [2026-12-23 14:25] Coordinator | STRATEGY_UPDATE
- **Контекст / Цель:** Обновление стратегии по запросу пользователя: тестирование в виртуальной машине, поддержка обоих тулкитов (GTK4 + Qt6), патчи в форках с последующей отправкой MR/PR и координацией в upstream open-source проектах.
- **Сделано:**
  - Проект перенесён в `/home/meowness/Documents/my_projects/duopointer`.
  - Создан документ `UPSTREAM_STRATEGY.md` с картой площадок, правилами атомарных патчей и шаблоном RFC-координации через `wayland-devel@lists.freedesktop.org`.
  - Обновлён `PLAN.md` (Фаза 0 — разворачивание VM со снапшотами; Фаза 3 — оба тулкита GTK4 и Qt6; Фаза 5 — публикация MR/PR и RFC в upstream).
- **Передача (Handoff) / Блокеры:**
  - Проект всё ещё в фазе проектирования; ждём подтверждения пользователя для перехода к Фазе 0.

### [2026-12-23 14:30] Coordinator | VISION_N_AGENTS
- **Контекст / Цель:** Посмотрели референсное видео пользователя (множество цветных курсоров `AI 04`, `AI 06`, `AI 12`, `AI 25` со шлейфами, параллельно работающих с таблицами и графиками в одном приложении). Уточнена конечная цель: параллельное управление ОС множеством ИИ-агентов + человеком.
- **Сделано:**
  - Обновлены `README.md`, `ARCHITECTURE.md`, `UPSTREAM_STRATEGY.md`: архитектура масштабирована с 2 курсоров на произвольное число **N курсоров/seats** (динамические `seat_id`, программный Agent Input Gateway на базе `ext-transient-seat-v1` / `zwlr_virtual_pointer_v1` / `zwp_virtual_keyboard_v1`, визуальный оверлей с цветными курсорами, бейджами и шлейфами).
  - Утверждён подход к upstream: маленькие атомарные коммиты/MR в GTK4 (как багфиксы `GdkSeat`), Qt6, браузеры (приведение Wayland-бэкенда к W3C Pointer Events) и единый RFC в `wayland-devel`.
- **Передача (Handoff) / Блокеры:**
  - Архитектура и стратегия согласованы. Готовы к старту Фазы 0 по команде пользователя.

### [2026-12-24 02:36] qa-env + Coordinator | T0.1, T0.3, T0.4
- **Контекст / Цель:** Аудит хост-окружения, настройка локальной git-идентичности и выбор технологического стека.
- **Сделано:**
  - Проверен GitHub-профиль `alexandra-seredkina`: локальный git-репозиторий настроен на `Aleksandra Seredkina <140647795+alexandra-seredkina@users.noreply.github.com>` (глобальный конфиг не затронут).
  - Аудит ОС: Kali GNU/Linux 2026.3, ядро 7.1.5, текущая сессия X11 (XFCE, `DISPLAY=:0.0`).
  - В системе установлены: `qemu-system-x86_64`, `virsh`, `virt-manager`, `/dev/kvm` (пользователь в группах `kvm`, `libvirt`), `gcc 16.2`, `clang 21.1`, `rustc 1.99.0`, `cargo 1.99.0`, `wayland-server 1.26.0`, `wayland-client 1.26.0`, `wayland-protocols 1.49`, `xkbcommon 1.13.1`, `egl 1.5`, `glesv2 3.2`, `pixman-1 0.46.4`, а также `firefox`, `chromium`, `google-chrome`.
  - Создан интерактивный HTML5-стенд `tests/web-testbed/index.html` для проверки одновременного перетаскивания 4 слайдеров и 4 узлов, фокуса окна и `PointerEvent`.
- **Решения / Находки:**
  - `libwlroots-dev` в apt устарел (`0.15.1`), тогда как `rustc 1.99` + `cargo` и системные `wayland-server`/`egl`/`glesv2`/`xkbcommon` уже установлены. **Выбран стек композитора: Rust (`wayland-server` / `Smithay` или кастомный Wayland-сервер с `winit` + `softbuffer`/GL)** — собирается без прав root и запускается прямо в окне поверх текущего X11 и в QEMU/KVM VM.
  - Целевые тулкиты: **GTK4** (4.24.1) и **Qt6** (6.11.2); браузеры: **Firefox** и **Chromium**.
- **Передача (Handoff) / Блокеры:**
  - Переходим к Фазе 1 (`compositor`): создаём Rust-крейт композитора в `compositor/`, запускаем его в nested-режиме с N цветными курсорами, бейджами, шлейфами и Agent Input Gateway.

### [2026-12-24 02:41] compositor + qa-env | T1.1–T1.3, T2.1, T2.3, T2.4
- **Контекст / Цель:** Реализация и верификация MVP Wayland-композитора DuoPointer на Rust с N курсорами, виртуализацией `wl_seat`, гибридным `wl_touch`, Agent Input Gateway и QEMU/KVM VM-обвязкой.
- **Сделано:**
  - Написан и собран с 0 warnings Rust-композитор `compositor/` (`main.rs`, `state.rs`, `wayland.rs`, `router.rs`, `renderer.rs`, `gateway.rs`):
    - поддержка `wl_compositor`, `wl_shm`, `xdg_wm_base`, `wl_seat`, `wl_pointer`, `wl_touch`, `wl_keyboard`, `wl_output`;
    - рендеринг N цветных курсоров с бейджами (`AI 01`..`AI 06`, `Human`) и плавными шлейфами;
    - per-client виртуализация `wl_seat` + одновременное `xdg_toplevel.activated`;
    - авто-переход в `wl_touch` при одновременном нажатии нескольких курсоров в одном окне + профили по `app_id`;
    - Unix-сокет Agent Input Gateway (`/tmp/duopointer-gateway.sock`) с JSON-командами.
  - Написан скрипт роя агентов `tools/agent_swarm_demo.py` (6 параллельных ИИ-курсоров) и скрипт QEMU/KVM VM с двумя `virtio-mouse-pci` (`tools/vm/run-vm.sh`).
  - Пройдены unit-тесты (`cargo test`: 2/2 ok) и живой E2E-тест на `DISPLAY=:0.0` (композитор поднял `WAYLAND_DISPLAY=duopointer-0`, 6 агентов отработали 2s и корректно очистились).
- **Передача (Handoff) / Блокеры:**
  - Следующий шаг: протестировать реальные Wayland-окна (Firefox / GTK4 / Qt6) внутри `WAYLAND_DISPLAY=duopointer-0`, добавить `wl_data_device` (D&D) и клавиатурный ввод (`T2.2`, `T2.5`), а затем перейти к форку и первым атомарным патчам в GTK4 (Фаза 3).

### [2026-12-24 02:47] compositor + toolkit + qa-env | DEMO_MEDIA + GTK4_AUDIT
- **Контекст / Цель:** Добиться рендеринга 2 независимых Wayland-окон с 8 ИИ-агентами, записать медиа-материалы (PNG/MP4/GIF) для README и RFC, и провести первый аудит upstream GTK4 `main`.
- **Сделано:**
  - Найден и исправлен баг коллизии `protocol_id` между несколькими клиентами в `wayland.rs` (перевели ключи `surface_to_window`, `pending_buffers`, `buffer_data` на `(ClientId, u32)`).
  - Добавлены `wl_data_device_manager`, `wl_subcompositor`, встроенный захват кадров (`screenshot` / `record`) и нативный Wayland-клиент `demo_window`.
  - Записаны и проверены визуально: `media/duopointer-8agents-dualwindow.png`, `.mp4`, `.gif` (2 независимых окна одновременно `ACTIVATED`, 8 ИИ-агентов + Human одновременно тянут 8 слайдеров).
  - Обновлён `README.md` как витрина проекта с GIF, скриншотом и таблицей upstream-трекера.
  - Проведён аудит upstream GTK4 `main` (`toolkits/gtk4-multiseat-audit.md`): найдены конкретные баги с хардкодом `gdk_display_get_default_seat()` в `gdk/wayland/gdkpopup-wayland.c:300,1335` и `gdktoplevel-wayland.c:2204`.
- **Передача (Handoff) / Блокеры:**
  - Готов первый кандидат на атомарный upstream MR в GTK4 (`gdkpopup-wayland.c`). Следующий шаг: проверить Firefox с `tests/web-testbed/index.html` внутри композитора и написать первый патч GTK4.

### [2026-12-24 02:56] toolkit + compositor + browser | GTK4_MR1 + CHROMIUM_LIVE
- **Контекст / Цель:** Подготовить первый upstream-ready патч в GTK4 по правилам `CONTRIBUTING.md` и GNU-стилю кода, а также запустить реальный браузер с `tests/web-testbed/index.html` внутри `duopointer-compositor`.
- **Сделано:**
  - Изучен `CONTRIBUTING.md` и кодовая база `gdk/wayland/gdkpopup-wayland.c` в GTK4 `main`.
  - Создан минимальный атомарный патч `patches/gtk4/0001-wayland-Use-the-seat-with-the-latest-implicit-grab-f.patch` (+37/-3 строк, GNU-стиль, 0 ABI/API-изменений) + черновик MR `patches/gtk4/MR-0001-description.md`: выбор `GdkSeat` с самым свежим implicit grab serial и корректный `gdk_seat_ungrab(popup->grab_input_seat)`.
  - В композиторе добавлены `XdgPositioner`/`XdgPopup` и исправлен жизненный цикл `wl_callback.done` (перенос из `Frame` в `Commit`), после чего **реальный немодифицированный Chromium** (`--ozone-platform=wayland`) успешно отрендерил `tests/web-testbed/index.html` внутри `duopointer-compositor` и принял **4 одновременных ИИ-курсора** (`Active Pointers: 4`, 4 независимых `PointerEvent` `pointerId`, `Window Focused`).
  - Скриншот сохранён в `media/duopointer-browser-testbed.png` и добавлен в `README.md`.
- **Передача (Handoff) / Блокеры:**
  - Следующий шаг: протестировать компиляцию и прогон GTK4 MR #1 в VM, написать MR #2 (`gdktoplevel-wayland.c:2204`), а также начать исследование `ui/ozone/platform/wayland/` в Chromium / `widget/gtk` в Firefox для проброса `pointerType: "mouse"` с разными `pointerId`.

### [2026-12-24 03:01] toolkit + browser + Coordinator | GTK4_MR2 + QT6_BROWSER_AUDITS
- **Контекст / Цель:** Подготовить независимый GTK4 MR #2, провести аудит Qt6, Firefox и Chromium, настроить remote на GitHub.
- **Сделано:**
  - Настроен `origin` на `https://github.com/alexandra-seredkina/duopointer.git` (для `git push` требуется авторизация пользователя).
  - Написан и экспортирован независимый атомарный патч GTK4 MR #2 (`patches/gtk4/0002-wayland-Use-the-seat-with-the-latest-implicit-grab-f.patch`, +31/-1 строк) + `MR-0002-description.md`. Оба патча `0001` и `0002` проверены `git apply --check` против `GTK4 main` (чисто!).
  - Добавлен воспроизводимый Docker-скрипт `toolkits/verify-gtk4-patches.sh` для изолированной сборки `gdk/libgdk.a` в Fedora 42.
  - Проведены точечные аудиты upstream:
    - **Qt 6** (`toolkits/qt6-multiseat-audit.md`): `QWaylandDisplay` уже поддерживает `mInputDevices`, найдены 2 цели в `qwaylandinputdevice.cpp` (`QPointingDevice` для мыши per-seat и `lastInputDevice()`).
    - **Firefox** (`browser/browser-wayland-audit.md`): найден точный хардкод `widget/gtk/nsWindow.cpp:870` (`aGeckoEvent.pointerId = 1;`) — идеальная цель для минимального W3C Pointer Events патча.
    - **Chromium** (`browser/browser-wayland-audit.md`): `WaylandConnection` хранит единственный `seat_`, `WaylandEventSource` — единственный `pointer_location_`; расписан план из 3 атомарных CL.
- **Передача (Handoff) / Блокеры:**
  - Готово к пушу на GitHub (`git push -u origin main`) и запуску `toolkits/verify-gtk4-patches.sh` для финальной проверки компиляции GTK4 перед отправкой MR #1 и MR #2 на `gitlab.gnome.org`.

### [2026-12-24 03:10] toolkit + Coordinator | GTK4_BUILD_VERIFIED
- **Контекст / Цель:** Опубликовать `duopointer` на GitHub и проверить чистую компиляцию GTK4 MR #1 и MR #2 в изолированном Docker-контейнере.
- **Сделано:**
  - `main` запушен на `https://github.com/alexandra-seredkina/duopointer` через SSH.
  - Прогнана полная изолированная сборка `GTK4 main` + оба патча (`0001`, `0002`) в `fedora:rawhide` через `toolkits/verify-gtk4-patches.sh`: `[129/189] gdkpopup-wayland.c.o`, `[141/189] gdktoplevel-wayland.c.o`, `[189/189] Linking static target gdk/libgdk.a` — **0 ошибок и 0 предупреждений** со всеми строгими `-Werror` флагами GTK4 (GCC 16.2).
- **Передача (Handoff) / Блокеры:**
  - Патчи GTK4 MR #1 и MR #2 готовы к отправке на `gitlab.gnome.org/GNOME/gtk` (форк + 2 отдельных MR). Далее: аналогичные атомарные патчи для Firefox (`widget/gtk/nsWindow.cpp:870`) и Qt 6 (`qwaylandinputdevice.cpp`), затем RFC в `wayland-devel@lists.freedesktop.org`.

### [2026-12-24 03:27] Coordinator + browser | GTK4_ISSUES_FILED + WAYLAND_DEVEL_SUB
- **Контекст / Цель:** Опубликовать первые upstream-патчи в GTK4 (в обход лимита форков нового аккаунта), запросить права на форки у GNOME Infrastructure и подписаться на `wayland-devel@lists.freedesktop.org`.
- **Сделано:**
  - Создан Issue #1 в `GNOME/gtk` с прикреплённым патчем `0001-wayland-popup-grab-seat.patch`: https://gitlab.gnome.org/GNOME/gtk/-/work_items/8652
  - Создан Issue #2 в `GNOME/gtk` с прикреплённым патчем `0002-wayland-toplevel-titlebar-seat.patch`: https://gitlab.gnome.org/GNOME/gtk/-/work_items/8653
  - Подана заявка в GNOME Infrastructure на снятие лимита форков для `@Meowness`: https://gitlab.gnome.org/Infrastructure/Infrastructure/-/work_items/2501
  - Отправлен запрос подписки `itsec.seredkina@gmail.com` на Mailman 3 (`wayland-devel.lists.freedesktop.org`), обновлён `RFC-wayland-devel.md` и `README.md` со ссылками на реальные Issue.

### [2026-12-24 03:31] Coordinator + toolkit + browser | RFC_SENT + QT6_FIREFOX_PATCHES
- **Контекст / Цель:** Отправить RFC в `wayland-devel@lists.freedesktop.org` и подготовить первые патчи/предложения для Qt 6 и Firefox.
- **Сделано:**
  - RFC отправлен в `wayland-devel@lists.freedesktop.org` от `itsec.seredkina@gmail.com` (`Message ID: 1a2a53cabbf543bf`).
  - GNOME Accounts Automation ответил в `infra#2501`, что лимит форков увеличится автоматически в течение ~30 минут после добавления SSH-ключа.
  - Написан атомарный патч Qt 6 (`patches/qt6/0001-wayland-Register-per-seat-mouse-QPointingDevice.patch`, +12 строк) + описание для Qt Gerrit (`GERRIT-0001-description.md`).
  - Подготовлено предложение/патч-дизайн для Firefox (`patches/firefox/BUGZILLA-0001-description.md`) по W3C Pointer Events Level 3.
  - Обновлён `README.md` (таблица upstream-трекера) и запушено на GitHub.

### [2026-12-24 03:35] compositor | T2.2
- **Контекст / Цель:** Добавить в `duopointer-compositor` арбитраж клавиатуры, скролл (`wl_pointer.axis`), команды `key`/`scroll` в Agent Input Gateway и режим `--seats N` для прямого тестирования multi-seat патчей GTK4/Qt6.
- **Сделано:**
  - В `wayland.rs`, `router.rs`, `gateway.rs`, `main.rs`, `renderer.rs` добавлены: `wl_keyboard` (enter/leave/key/repeat_info) без сброса одновременного `activated` фокуса окон, `wl_pointer.axis` (колесо мыши + `scroll` через Gateway), `key` через Gateway и флаг `--seats N` (создаёт `seat0..seatN-1` и выводит `SEATS: N` в HUD).
  - Собрано и проверено `cargo test` (2/2 ok, 0 warnings в `duopointer-compositor`).
