# Redox on the Avnet Ultra96-V2 (Zynq UltraScale+ ZU3EG)

State 2026-11-16: **M3 reached: networked, root on SD.** Redox boots from
U-Boot (`bootefi`) with its root filesystem on the SD card and is reachable
over the onboard USB Ethernet: DHCP, ping, **SSH as root by key**
(`ssh root@192.0.2.182`). 4 Cortex-A53, GIC-400, generic timer, Cadence
UART console, 1.7 GB RAM. Files survive a reboot (`shutdown -r` resets
through PSCI). Boot to login ~14 s. No display yet.

- **SD** (sdhcid, hwd from the initfs): SDHCI v3, base clock 187.5 MHz from
  `clock-frequency`, high speed 46.9 MHz 4-bit, PIO, interrupt-driven waits
  (200 us poll, then sleep): ~19 MB/s raw reads, ~6 MB/s cold file reads
  through redoxfs, 6-9 MB/s file writes (checksum-verified; don't verify
  through a Redox pipe, pipes corrupt big streams). The remaining sdhcid CPU
  time (~0.3 core while reading) is the PIO word copy; ADMA2 removes it.
- **USB** (xhcid platform mode on DWC3 2.90a, hwd from the root fs): USB1
  `fe300000` host, onboard USB2744 hub, usbhubd.
- **Ethernet** (lan75xxd, LAN7500 `0424:7500`, MAC from its EEPROM
  `02:00:00:00:00:05`): 1000 Mbit/s full duplex link, no FCS errors; ping
  ~7 ms; SSH/scp ~1.0 MiB/s up, ~0.7 MiB/s down (verified). The limit is
  per-transfer latency in the USB stack (TX is one synchronous bulk write per
  frame), not CPU.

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
| xHC commands never complete; events at physical 0 (JTAG) | zeroed frames left dirty in the cache, evicted over xhcid's uncached ERST | kernel `a9e234df`: clean+invalidate after zeroing |
| (preventive) DMA vs doorbell ordering | no barriers between Normal-NC DMA writes and Device MMIO | base `5883823d`: xhcid barriers |
| hub children: Address Device transaction error | two ports reset at once, two devices at address 0 | base `b9f50c56`: usbhubd serialises reset+address |
| all 4 CPUs stuck in TLB shootdown under network load | LL/SC livelock: spin loop swapping the same byte as the sender | kernel `cdb902af`: load before swap |
| ~20 USB transfers/s, 100 ms latency spikes | xhcid cleared IMAN.IP after draining the event ring | base `09e25890`: clear before drain |
| dtb compatible "snps,dwc3" seen as two strings | dt-interface joined compatibles with ',' | base `81c9c1f0` |

## Next

- Network throughput: overlap TX transfers (async bulk-out) in lan75xxd,
  measure xhcid per-transfer latency.
- SD: ADMA2 (the PIO copy is the remaining CPU cost).
- Display (DisplayPort, ZynqMP DPSUB).
- Wi-Fi on mmc1 `ff170000`: SDIO ID 0x0296:0x5347 (Microchip WILC1000/3000 family; read 2026-11-16), one SDIO function. It only answers after its enable line MIO7 (WIFI_EN, active-low reset) is pulsed low then high: `U96_UBOOT_PRE="gpio clear 7; sleep 0.1; gpio set 7; sleep 0.1"` for u96-cycle.sh / u96-boot-redox.py. Redox needs a ZynqMP GPIO driver to do this itself. No non-GPL WILC host driver is known; firmware is wilc3000_wifi_firmware.bin (linux-firmware).
- hwd device-tree probing is done (drivers/dt-interface, hwd.d/*.toml); new platform drivers only need an hwd.toml.

### netstack RX gating experiment (2026-11-16, not kept)
Reading the network device only after a driver "readable" event (flag
cleared on EWOULDBLOCK) cut lan75xxd main-loop wake-ups 995k -> 27k for the
8 MiB up+down test, but ping rose 5.8 -> 23.7 ms and throughput fell
(1.33/1.30 -> 0.98/1.20 MiB/s): the empty reads on every socket poll were
also what picked new frames up quickly; the driver -> netstack fevent path
takes ~20 ms. Fix that path first (driver-network posts EVENT_READ only
during tick; see its FIXME). Diff kept in ~/redoxos-arm/handoff/netstack-rx-gate.patch.txt.
Why the fevent path is slow (kernel, all architectures): a cross-CPU wakeup
(`context::wakeup_context`) queues the context on the target CPU and sends
the Wakeup IPI to *all* other CPUs; the IPI handler (x86 and aarch64 alike)
only moves it to that CPU's local wakeup list. An idle CPU leaves `wfi` and
runs it at once, a busy one only at its next timer tick (100 Hz -> up to
10 ms) or when its current context blocks. Under scp every hop of
driver rx thread -> driver main -> netstack -> sshd can wait a tick.
Options: preempt on wakeup when the woken context has waited/has priority,
a shorter tick, or an IPI to the owning CPU only. Shared scheduler change:
test on the SP3 too.

### Network performance work, 2026-11-16 (8 MiB scp, tools/arm/u96-nettest.sh)
| step | up/down MiB/s | idle ping | notes |
|---|---|---|---|
| start of day | 0.07/0.07 | 247 ms | TLB livelock fixed first |
| xhcid EINT/IP before drain (base 09e25890) | 1.05/0.71 | 7 ms | |
| lan75xxd batched tx (base) | 1.33/1.30 | 5.8 ms | |
| scheduler: wakeup preemption, IPI to owner, 2.25 ms tick (kernel 8c458a4c) | 1.69/1.70 | 4.2 ms | |
| netstack listener fix (surface-pro3 cf0a2e2b = arm64 c5418d52) | 1.69/1.68 | 3.7 ms | idle tcp requests 14,500/s -> 0 |
| WaitQueue::send wakes one (kernel 4caaff05 + 23270569) | 1.82-1.88/1.82-1.84 | 2.6 ms | xhcid CPU 6.2 -> 1.1 s/10 s |
Remaining CPU per 10 s of upload: lan75xxd ~1.5 s, xhcid ~1.1 s, netstack
~1.0 s: the cores are mostly idle, so the limit is per-transfer latency
(one bulk transfer in flight per direction, ~3.6 scheme requests each with
JSON). Open: relibc Cond::signal is a broadcast (src/sync/cond.rs).
