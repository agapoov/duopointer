# DuoPointer QEMU/KVM Test VM

`run-vm.sh` launches an isolated Linux VM with:
* KVM hardware acceleration (`/dev/kvm`);
* **Two independent virtual mice** (`virtio-mouse-pci` × 2) for native multi-seat testing;
* SSH forwarding on `localhost:2222`;
* `qcow2` snapshots for safely testing patched GTK4, Qt6, Firefox, and Chromium builds.

## Quick Start

```bash
mkdir -p tools/vm/images
qemu-img create -f qcow2 tools/vm/images/duopointer-test.qcow2 30G
chmod +x tools/vm/run-vm.sh

# Install from ISO (Fedora Workstation / Arch / Debian Testing with Wayland):
./tools/vm/run-vm.sh tools/vm/images/duopointer-test.qcow2 /path/to/distro.iso

# Normal boot:
./tools/vm/run-vm.sh tools/vm/images/duopointer-test.qcow2

# Snapshot / rollback:
qemu-img snapshot -c clean-base tools/vm/images/duopointer-test.qcow2
qemu-img snapshot -a clean-base tools/vm/images/duopointer-test.qcow2
```
