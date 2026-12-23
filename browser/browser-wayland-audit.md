# Browser Wayland Multi-Seat Audit (Firefox & Chromium)

Цель: привести Wayland-бэкенды браузеров в соответствие со спецификацией **W3C Pointer Events** (поддержка нескольких одновременных `PointerEvent` с `pointerType: "mouse"` и уникальными `pointerId` при нескольких `wl_seat`).

---

## 1. Firefox (`mozilla/gecko-dev`) — Приоритет #1 (минимальный и самый чистый патч)

* **Файл и строка:** `widget/gtk/nsWindow.cpp:870`:
  ```cpp
  aGeckoEvent.pointerId = 1;
  ```
* **Проблема:** Firefox использует GTK (который уже различает `GdkDevice*` / `GdkSeat*` для разных `wl_seat`), но при трансляции в `WidgetMouseEvent` **жёстко зашивает `pointerId = 1`** для всех мышей. В результате два курсора сливаются в один `PointerEvent` поток, и веб-приложения не могут отличить Курсор A от Курсора B.
* **План атомарного патча (Bugzilla / Phabricator):**
  1. Завести лёгкую таблицу соответствия `GdkDevice* -> uint32_t pointerId` (default seat pointer всегда получает `1` для 100% обратной совместимости со старыми сайтами; дополнительные `GdkSeat` указатели получают стабильные ID `>= 2`, например `100 + index`).
  2. Проставлять `aGeckoEvent.pointerId` из этой таблицы в `InitMouseEvent()` / `OnMotionNotifyEvent()` / `OnButtonPressEvent()` / `OnButtonReleaseEvent()`.
  3. Добавить мочитест / gtest для `WidgetMouseEvent` с несколькими `pointerId` типа `eMouse`.
  4. **Подача в Bugzilla:** «Align GTK/Wayland mouse events with W3C Pointer Events Level 3 (`pointerId` per `GdkDevice`/`wl_seat`)».

---

## 2. Chromium (`ui/ozone/platform/wayland/`) — Приоритет #2 (архитектурный рефакторинг)

* **Файлы и строки:**
  * `ui/ozone/platform/wayland/host/wayland_connection.cc:296, 344, 395, 454`:
    Хранит **единственный** `std::unique_ptr<WaylandSeat> seat_;` — дополнительные `wl_seat` от композитора игнорируются.
  * `ui/ozone/platform/wayland/host/wayland_event_source.cc:379, 446, 492`:
    Хранит единственную координату `pointer_location_` и создаёт `ui::MouseEvent` без per-seat `PointerDetails(EventPointerType::kMouse, seat_pointer_id)`.
* **План серии атомарных CL (Chromium Gerrit / `ozone-dev`):**
  1. **CL #1 (Подготовительный рефакторинг):** заменить `seat_` на `std::vector<std::unique_ptr<WaylandSeat>> seats_` в `WaylandConnection` с сохранением `seat()` как геттера первичного seat (`seats_[0]`).
  2. **CL #2 (Per-seat pointer state):** перенести `pointer_location_` и флаги кнопок в per-seat структуру в `WaylandEventSource` и прокидывать `PointerDetails(EventPointerType::kMouse, seat_id)` в `ui::MouseEvent`.
  3. **CL #3 (Unit-тесты):** добавить тесты в `wayland_pointer_unittest.cc` с двумя `MockWaylandSeat`.

---

## 3. Что работает уже сегодня (без патчей браузера)
Через наш композитор `duopointer-compositor` в режиме `virtual-seat-hybrid` (трансляция N курсоров в `wl_touch`) **немодифицированный Chromium** уже принимает **4+ одновременных `PointerEvent`** с разными `pointerId` (`media/duopointer-browser-testbed.png`). Патчи выше нужны для следующего шага — чтобы те же N курсоров приходили в браузер как полноценные `pointerType: "mouse"` с независимым `:hover`, правым кликом и колёсиком.
