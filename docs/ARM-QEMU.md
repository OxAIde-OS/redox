# Redox on aarch64: QEMU `virt` (level-1 debug target)

Branch `arm64` of the private forks on git.example.invalid, forked from
`surface-pro3`, so every SP3 fix is inherited:

| Repo | Checkout | Branch |
|---|---|---|
| `user/redox` (build system, configs, recipes) | this tree | `arm64` |
| `user/redox-base` | `recipes/core/base/source` (`base = "local"`) | `arm64` |
| `user/redox-{kernel,relibc,bootloader,redoxfs}` | `recipes/core/<name>/source` (fetched by the cookbook) | `arm64` |

No `.patch` files: changes are commits on these branches. Remotes in each
fork checkout: `origin` = the fork (cookbook fetches it, push disabled),
`fork` = the fork for pushes, `upstream` = gitlab.redox-os.org (push
disabled). **Push before any fetching build** (`make f.X`, `u.X`, a clean
build): the cookbook resets the branch to `origin/arm64` and drops unpushed
commits. `make cr.X` rebuilds without fetching. The plan for the four ARM
boards is in `~/redoxos-arm/PLAN.md`.

State 2026-11-15: boots to a root login on the serial console in ~20 s
(TCG on x86_64), 2 CPUs, root on NVMe, e1000 with DHCP, USB keyboard on
xHCI, ping to the host works. gdb attaches with kernel symbols.

## Checkout and build

```sh
git clone -b arm64 -o fork https://github.com/OxAIde-OS/redox.git redox
cd redox
git clone -b arm64 -o fork https://github.com/OxAIde-OS/base.git \
    recipes/core/base/source
cat > .config <<EOF
ARCH=aarch64
CONFIG_NAME=qemu-virt
REPO_BINARY=1
FSTOOLS_IN_PODMAN=1
FSTOOLS_NO_MOUNT=1
CI=1

# Account-wide build-container git credentials (see ~/.local/bin/redox-build-creds)
_REDOX_BUILD_CREDS := $(shell $(HOME)/.local/bin/redox-build-creds $(CURDIR))
EOF
make all        # -> build/aarch64/qemu-virt/harddrive.img (podman cross build)
```

The `.config` line copies the read-only token and server certificate for the
private forks from `~/.config/redox-build/` into the build container.

`config/aarch64/qemu-virt.toml`: the server image; `base` from the local
checkout, `kernel`, `bootloader` and `relibc` built from their forks,
everything else from the binary aarch64 repo.

Rebuilding after changes (make does not notice them on its own):

| Changed | Command |
|---|---|
| base source | `make cr.base && rm -f build/aarch64/qemu-virt/repo.tag && make all` |
| kernel/relibc/bootloader/redoxfs, committed and pushed | `make r.kernel` (fetch + rebuild), `rm -f build/aarch64/qemu-virt/repo.tag`, `make all` |
| same, local edits not pushed yet | `make cr.kernel`, then as above |

## Run and debug

```sh
tools/arm/qemu-virt.sh              # serial console + QEMU monitor on this terminal (Ctrl-A x quits)
tools/arm/qemu-virt.sh -b -t 600    # background, stops after 600 s
socat - UNIX-CONNECT:build/aarch64/qemu-virt/serial.sock    # attach to its serial console
#  log: build/aarch64/qemu-virt/serial.log, monitor: monitor.sock, pid: qemu.pid
tools/arm/qemu-virt.sh -G           # halt at reset, gdb stub on :1234
tools/arm/gdb-kernel.sh -ex 'b kstart' -ex c
```

Login `root` / `password`. Guest SSH would be on host port 8022 (no sshd in
this image yet). `-s N`, `-m MB`, `-n` (no network), `-u` (no USB),
`-d int,guest_errors` (QEMU log), `-x '...'` (extra QEMU args).

Machine: `virt`, GICv2, `cpu max`, edk2 AAVMF firmware, **device tree mode
(`acpi=off`)**, NVMe disk, e1000 NIC, qemu-xhci + USB keyboard. Override with
`GIC=3` or `ACPI=on` in the environment (both currently fail, see below).
Don't start a second instance while one runs (the script refuses), and don't
`pkill -f` a pattern that is also in your own command line.

## Fixes made to get here

| Where | Problem | Fix |
|---|---|---|
| base Makefile | `tcowd`, `pciprobe` use x86 port I/O | x86 only (also the tcowd service) |
| acpid | x86-only `sci`/`ec_tick` used in the event loop | placeholders outside x86 |
| kernel `4cf235dd` | fdt crate takes the direct parent as interrupt parent; QEMU's `/timer` inherits it from `/` → kernel panic `MissingRequiredProperty("interrupt-cells")` in DT mode | resolve the interrupt parent per the DT spec in `get_interrupt` |
| kernel `9b5e6cce` | irq scheme used the GIC's "mapped" flag as "already opened" → every phandle IRQ open failed with EEXIST | separate `reserved` flag |
| same | userspace IRQs were EOI'd only when the driver acked → GIC running priority stayed raised, timer blocked, driver never scheduled: system froze at the first PCI INTx | mask + EOI in the handler, unmask on ack (what x86 does for level IOAPIC lines) |
| same | GICv2 `irq_disable` wrote back the read enable mask → disabled every enabled IRQ in that group of 32 | write only the IRQ's bit |
| same | "unexpected irq num 1023" flood | spurious IDs 1020–1023 are not reported |
| nvmed | executor always told `intx: false` → INTx never acked, queue init timed out | pass the real interrupt method |
| relibc `2cbf7c50` | `__cxa_thread_finalize` kept the dtor list borrowed while calling dtors → `RefCell already borrowed` panic at exit (rm, mkdir) | pop one entry at a time |

## Known gaps (next work)

- **No MSI/MSI-X on aarch64** (`irq_helpers.rs` `unimplemented!`): virtio
  devices panic, so the disk is NVMe and the NIC e1000. Needs GICv2m / GICv3 ITS.
- **GICv3**: the kernel does not bring up secondary CPUs with GICv3, and
  boot is much slower there; not investigated.
- **ACPI mode** (`ACPI=on`): pcid has no device tree, so PCI INTx falls back to
  "IRQ 9" and nothing gets interrupts. Needs `_PRT` routing via acpid.
- `hwd`'s device-tree backend only prints the tree; platform (non-PCI) devices
  are not probed. Needed for every real board (PLAN.md Phase 1).
- `ifconfig` shows MAC 00:00:00:00:00:00 although DHCP works.
- audiod exits (no audio device), inputd logs `invalid path ''`.
- No sshd/openssh in this image yet.
