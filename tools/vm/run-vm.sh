#!/usr/bin/env bash
set -euo pipefail

# DuoPointer QEMU/KVM Test VM Launcher
# Exposes TWO independent virtio-mouse-pci devices + virtio-gpu for clean Wayland/GTK4/Qt6/Browser testing.

IMAGE="${1:-tools/vm/images/duopointer-test.qcow2}"
ISO="${2:-}"
RAM="${RAM:-4096}"
CPUS="${CPUS:-4}"

if [[ ! -f "$IMAGE" ]]; then
  echo "VM image not found: $IMAGE"
  echo "Create one first, e.g.:"
  echo "  mkdir -p tools/vm/images"
  echo "  qemu-img create -f qcow2 $IMAGE 30G"
  echo "  $0 $IMAGE /path/to/fedora-or-debian.iso"
  exit 1
fi

EXTRA_ARGS=()
if [[ -n "$ISO" ]]; then
  EXTRA_ARGS+=(-cdrom "$ISO" -boot d)
fi

exec qemu-system-x86_64 \
  -enable-kvm \
  -cpu host \
  -smp "$CPUS" \
  -m "$RAM" \
  -machine q35 \
  -drive file="$IMAGE",format=qcow2,if=virtio \
  -device virtio-gpu-pci \
  -device virtio-keyboard-pci \
  -device virtio-mouse-pci,id=mouse0 \
  -device virtio-mouse-pci,id=mouse1 \
  -netdev user,id=net0,hostfwd=tcp::2222-:22 \
  -device virtio-net-pci,netdev=net0 \
  -display gtk \
  "${EXTRA_ARGS[@]}"
