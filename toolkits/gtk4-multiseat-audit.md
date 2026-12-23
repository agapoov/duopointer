# GTK4 Multi-Seat Audit (`main` branch)

Аудит актуальной ветки `main` (`https://gitlab.gnome.org/GNOME/gtk`) для подготовки серии **маленьких атомарных MR** в upstream.

## Найденные конкретные баги multi-seat в `gdk/wayland/`

### 1. Popup grab/ungrab хардкодит `default_seat` (Приоритет #1 — идеальный первый MR)
* **Файлы и строки:**
  * `gdk/wayland/gdkpopup-wayland.c:1335` (`gdk_wayland_surface_present_popup`):
    ```c
    seat = gdk_display_get_default_seat (surface->display);
    result = gdk_seat_grab (seat, surface);
    ```
  * `gdk/wayland/gdkpopup-wayland.c:300` (`gdk_wayland_popup_hide_surface`):
    ```c
    GdkSeat *seat = gdk_display_get_default_seat (display);
    gdk_seat_ungrab (seat, surface);
    ```
* **Симптом:** когда второй курсор (`wl_seat` #2) открывает контекстное меню или popover в GTK4-приложении на Wayland, GTK4 пытается сделать `gdk_seat_grab` и `xdg_popup_grab` на `default_seat` (`seat0`) вместо того `seat`, который инициировал событие (имеет последний implicit grab serial). Композитор отклоняет grab или меню привязывается не к тому курсору, а при закрытии `ungrab` вызывается на `seat0`.
* **Атомарный фикс (MR #1):**
  1. Определять активный `GdkWaylandSeat` с самым свежим implicit grab serial среди всех `gdk_display_list_seats()` (с fallback на `default_seat`), сохранять `popup->grab_seat` в `GdkWaylandPopup`.
  2. Использовать `popup->grab_seat` при `gdk_seat_grab`, `xdg_popup_grab` и `gdk_seat_ungrab` (в `gdk_wayland_popup_hide_surface`).
  3. Добавить тест в `testsuite/gdk/`.

### 2. Titlebar gesture хардкодит `default_seat` (Приоритет #2 — MR #2)
* **Файл и строка:**
  * `gdk/wayland/gdktoplevel-wayland.c:2204`:
    ```c
    seat = gdk_display_get_default_seat (surface->display);
    wl_seat = gdk_wayland_seat_get_wl_seat (seat);
    serial = _gdk_wayland_seat_get_last_implicit_grab_serial (GDK_WAYLAND_SEAT (seat), NULL);
    ```
* **Симптом:** жесты заголовка окна (двойной клик/правый клик) вторым курсором отправляют `seat0` и устаревший `serial`, из-за чего композитор игнорирует действие.
* **Атомарный фикс (MR #2):** выбирать `GdkWaylandSeat` с последним implicit grab serial среди всех seats дисплея.

### 3. Виджеты GTK (Tooltip, Popover, Window, TextView) используют `gdk_display_get_default_seat()` (Приоритет #3 — серия MR)
* Найдено 21 место в `gtk/` (`gtkwindow.c:1870,2312,3912`, `gtkpopover.c:751`, `gtktooltip.c:371,709`, `gtktext.c`, `gtktextview.c`).
* Будем разбирать и отправлять по 1 файлу/виджету на отдельный MR после принятия первых фиксов в `gdk/wayland/`.

## Следующие шаги
1. Настроить сборку GTK4 внутри тестовой QEMU/KVM VM (или локального контейнера с `meson`/`ninja`).
2. Реализовать MR #1 (`gdk/wayland/gdkpopup-wayland.c`), сохранить чистый патч в `patches/gtk4/0001-wayland-popup-track-grab-seat.patch` и проверить в `duopointer-compositor`.
