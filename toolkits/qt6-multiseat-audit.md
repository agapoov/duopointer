# Qt 6 Wayland Multi-Seat Audit (`qtbase` `dev` branch)

Аудит актуального Wayland-плагина Qt 6 (`https://github.com/qt/qtbase`, путь `src/plugins/platforms/wayland/` — начиная с Qt 6.10 клиентский плагин перенесён из `qtwayland` в `qtbase`).

## Что уже хорошо в Qt 6
* `QWaylandDisplay` (`qwaylanddisplay.cpp:709`) **уже поддерживает массив `mInputDevices`** — при появлении нескольких `wl_seat` от композитора создаётся отдельный `QWaylandInputDevice` для каждого `seat` и корректно привязываются `text_input`, `data_device` и т.д.
* `QWaylandInputDevice` (`qwaylandinputdevice.cpp:421,440`) регистрирует `QPointingDevice` с именем `mSeatName` для тачпадов и тачскринов.

## Найденные узкие места (кандидаты на upstream Gerrit-патчи)

### 1. Регистрация отдельного `QPointingDevice` для мыши каждого `wl_seat`
* **Файл:** `src/plugins/platforms/wayland/qwaylandinputdevice.cpp:1231–1233`:
  ```cpp
  QWindowSystemInterface::handleMouseEvent(
      QPointingDevice::primaryPointingDevice(mParent->seatname()), event->local, ...);
  ```
* **Проблема:** для `wl_pointer` каждого `QWaylandInputDevice` не создаётся собственный `QPointingDevice` типа `PointerType::Generic` с привязкой к `mSeatName` (создаются только `mTouchPadDevice` и `mTouchDevice`), из-за чего `primaryPointingDevice(mParent->seatname())` при множественных мышах может откатываться на глобальную основную мышь.
* **Атомарный фикс (Gerrit Patch #1):** при получении `wl_seat::capability_pointer` регистрировать `QPointingDevice` с `PointerType::Generic` и `seatName = mSeatName` через `QWindowSystemInterface::registerInputDevice()` и передавать именно его в `handleMouseEvent()`.

### 2. Глобальный `lastInputDevice()` в `QWaylandDisplay`
* **Файл:** `qwaylandinputdevice.cpp:712` и `qwaylanddisplay.cpp`:
  Popup/grab/drag-операции часто берут `mQDisplay->lastInputDevice()` вместо конкретного `QWaylandInputDevice` события.
* **Атомарный фикс (Gerrit Patch #2):** сохранять `grabInputDevice` per-window/per-popup аналогично GTK4 MR #1.
