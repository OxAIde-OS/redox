# Redox on the Avnet Ultra96-V2 (Zynq UltraScale+ ZU3EG)

State 2026-11-15: **M2 reached.** Redox boots from U-Boot (`bootefi`) with
its **root filesystem on the SD card** (sdhcid, partition 3) and gives a root
bash on the serial console: 4 Cortex-A53 online, GIC-400, generic timer,
Cadence UART with RX interrupts, 1.7 GB RAM. Files written survive a reboot
(`shutdown -r` resets through PSCI). Boot to login ~14 s. The live image
(everything in RAM) still works (`BOOT=live`, the default of the cycle
script). No network, USB or display drivers yet.

SD card (sdhcid, devicetree-probed by hwd from the initfs): SDHCI v3, base
clock 187.5 MHz from `clock-frequency`, card at 25 MHz 4-bit, PIO and polled:
~11 MB/s reads, ~9 MB/s writes with 1 MiB requests (verified by checksums;
don't verify through a Redox pipe, pipes corrupt big streams).

## Setup on the board (done once)

- SD card (PetaLinux 2026.1, `u96v2-tgemm`, root `root`/`root`): partition 3
  added in free space, sectors 12584960-13813759 (600 MiB, type 83); MBR backup
  on the FAT partition as `mbr-backup-20261115.bin`. Holds the RedoxFS
  partition of `build/aarch64/ultra96v2/harddrive.img`.
- FAT partition: `redox/bootaa64.efi` = `bootloader-live.efi` (`BOOT=live`) or `bootloader.efi` (`BOOT=disk`), whichever the last cycle wrote.
- PetaLinux stays the default boot; Redox is started by hand from U-Boot:
  `load mmc 0:1 0x8000000 redox/bootaa64.efi; load mmc 0:1 0x100000 system.dtb; bootefi 0x8000000 0x100000`.

## Test cycle

```sh
tools/arm/u96-cycle.sh          # build, JTAG reset, write SD from PetaLinux (checksummed), boot Redox
tools/arm/u96-cycle.sh --no-build
BOOT=disk tools/arm/u96-cycle.sh   # root on the SD card (bootloader.efi, not -live)
tools/arm/u96-boot-redox.py        # boot Redox again without rewriting the card
tail -f ~/serial-logs/u96.log   # console (conserver `u96`, also `console u96`)
```

The script refuses to run when a fork checkout has commits the server lacks
(a fetching build resets checkouts to `origin/arm64`). It needs the HTTP server
on :8099 serving `~/redoxos-arm/serve` (started on demand) and `xsdb` from the
PetaLinux install. `tools/arm/u96-run.py 'cmd' ...` runs commands on PetaLinux.

Login on Redox: `root` / `password`.

## JTAG debugging

The FTDI on the JTAG/UART pod also does JTAG (`uaccess` ACL for the user). With
`/var/storage/petalinux/2026.1/components/xsct/bin/xsdb`:

```tcl
connect; after 3000         ;# let hw_server scan, else the APU is not listed
targets 9                   ;# Cortex-A53 #0
stop; rrd                   ;# PC, X0-X30
rrd sys 4; rrd sys 5; rrd sys 6   ;# ELR_EL1 / ESR_EL1 / FAR_EL1
mrd -size d <va> <count>    ;# memory through the current translation
```

`rst -system` with the debugger attached may leave A53 #0 in "Reset Catch";
`con` it (u96-cycle.sh does). Reading the kernel stack and `kernel::log::LOG` /
`dtb::serial::COM1` over JTAG found the panics that happened before the
console was up.

## Fixes that got it there (beyond QEMU)

| Symptom | Cause | Fix |
|---|---|---|
| CPU stuck in U-Boot's EL1 vector after `kernel_entry`, TTBRs garbage | bootloader turned the MMU off with dirty data cache (U-Boot runs at EL2 with caches on) | bootloader `1504b89`: clean+invalidate all D-cache levels by set/way before the EL2->EL1 drop / MMU off |
| no kernel output | Cadence UART driver commit lost (unpushed, then reset by a fetching build) | kernel `66940f37` restored |
| panic before console | root `model` property required | kernel `73b859ca` |
| FP trap after EL2 entry; GIC maintenance IRQ panic | CPACR_EL1 not set; fdt crate interrupt-parent | kernel `0147cd42` (found with QEMU `virtualization=on`) |
| fault at GIC init | only `/soc` children mapped as device memory; ZynqMP uses `/axi` | kernel `b31a01b5` |
| panic `device/mod.rs:30` | root node has no `interrupt-parent` | kernel `17d4bbf5` |
| pcid abort | no ECAM, port-I/O fallback `todo!()` | base `e6fb1f47`: empty bus |
| (preventive) stale instructions | no I-cache sync for executable mappings | kernel `c9f2c732`: `Arch::sync_icache` |
| uname/ls/cat abort "no filetable fd present" | prebuilt ion (old static relibc) as login shell | config: bash |

## Next

- SD: interrupts instead of polling, high speed (50 MHz), ADMA2.
- LAN7500 USB Ethernet: DWC3 host glue for xhcid + a LAN75xx driver.
- hwd device-tree probing is done (drivers/dt-interface, hwd.d/*.toml); new platform drivers only need an hwd.toml.
