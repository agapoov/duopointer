# Тестовая VM для DuoPointer (QEMU / KVM)

Скрипт `run-vm.sh` поднимает изолированную Linux-машину с:
* аппаратным ускорением KVM (`/dev/kvm`);
* **двумя независимыми виртуальными мышами** (`virtio-mouse-pci` × 2) для нативного тестирования multi-seat;
* пробросом SSH на `localhost:2222`;
* поддержкой снапшотов `qcow2` для безопасного тестирования пропатченных GTK4, Qt6, Firefox и Chromium.

## Быстрый старт

```bash
mkdir -p tools/vm/images
qemu-img create -f qcow2 tools/vm/images/duopointer-test.qcow2 30G
chmod +x tools/vm/run-vm.sh

# Установка ОС из ISO (рекомендуется Fedora Workstation / Arch / Debian Testing с Wayland):
./tools/vm/run-vm.sh tools/vm/images/duopointer-test.qcow2 /path/to/distro.iso

# После установки — обычный запуск:
./tools/vm/run-vm.sh tools/vm/images/duopointer-test.qcow2

# Создание/откат снапшота перед тестами патчей:
qemu-img snapshot -c clean-base tools/vm/images/duopointer-test.qcow2
qemu-img snapshot -a clean-base tools/vm/images/duopointer-test.qcow2
```
