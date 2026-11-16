# Surface Pro 3 on Redox: roadmap to a complete system (2026-11-11)

**Update 2026-11-13:** B1 (lid) and the EC are solved (the EC stays
silent after a cold boot until the OS's first Burst Enable; acpid now
sends one). B3's power button works through the EC (`_Q60`/`_Q61`), not
PM1. The GPU (§6) has i915 KMS running at boot. A2: a short nanosleep in
i915d never returned once on the SP3; ~41M short sleeps in QEMU (LAPIC and
PIT ticks) did not reproduce it; an EINTR spin from a stuck signal is the
other candidate, and the backend now logs one. gpu-host can pass its Alder
Lake iGPU to a nested Redox VM (vfio, `/dev/vfio/13`).

This is the index for the remaining work. It was written after reading every
note left so far and checking the open questions against the code and the
live SP3:

- `docs/SP3-HANDOFF.md`: day-to-day state, flashing, debugging aids
- `docs/SP3-GPU-HANDOFF.md`: LinuxKPI shim state
- `docs/SP3-WIFI-GPU.md`: Wi-Fi and GPU option analysis, measured registers
- `SURFACE-PRO3.md`: hardware table and the bug list
- `MESA-PORT.md`: Mesa and the render uAPI
- `docs/sp3-logs/`: Linux reference captures

Those stay the detailed references. Where they disagree with this file,
this file is newer (see "Stale statements" at the end).

Effort figures are rough guesses for planning, not commitments.

## 1. Where things stand

| Area | State on the real SP3 | Still to do |
|---|---|---|
| Boot | Live ISO from USB, remote reboot works | Install to SSD |
| USB (xhcid) | Works, Type Cover hot attach fixed | **Polls** (one busy core), boot stall still seen, hub hot-swap storm |
| Keyboard / touchpad | Works | Precision touchpad mode, gestures |
| Touch screen + pen | Works (`i2chidd`, 2026-11-11) | **Polls** (~20% of a core), single touch, no pressure |
| Ethernet (AX88179) | Works | Hotplug after boot |
| Wi-Fi (88W8897) | Works at boot, MSI driven, ~12 Mbit/s | Runtime switch, reconnect, card reset, 5 GHz scan |
| Backlight | 60% at boot, `backlight N` | Brightness keys |
| Lid | **Works (2026-11-13)**: acpid wakes the EC with a Burst Enable at start; i915d turns the backlight off on close | — |
| Audio | **Speakers work (2026-11-15)**: ihdad starts at boot, ALC288 initialises, a test tone through audiod plays clean (fix: the PCH HDA had no-snoop DMA set, giving buzzy stale samples; speaker pin without headphone amp) | Headphone jack / switching (D2), mic (D3), HDMI audio controller fails reset |
| GPU | **i915d (LinuxKPI + drm-kmod i915) drives the panel at boot (2026-11-13)**: consoles and orbital on i915, llvmpipe for GL | vblank flips, dma-buf, 3D (Mesa crocus), see `SP3-GPU-HANDOFF.md` |
| Bluetooth | **Controller enumerates (port 6) and answers HCI** (`btusbd --probe`, 2026-11-13); cameras (UVC) on ports 7/8 | Host stack (§5) |
| Battery / power button / sleep | **`battery` works (2026-11-13)**: AC state, BAT0 percent/state/power/voltage via acpid (needed fixes in the vendored AML interpreter and acpid's EC handler); power button press+release shuts down | Battery in the GUI; no S3 on this firmware, only modern standby |
| Cameras, sensors | Nothing | Optional |

## 2. Gaps found in the existing notes

These were missing from the plan, or the plan assumed something the code
does not provide. Each is picked up in a workstream below.

1. **The kernel cannot deliver most device interrupts.** `ioapic.rs` maps
   only legacy IRQs 0–15, and maps an IRQ without a MADT override as
   edge / active high. There is no way to open a GSI above 15, or to ask
   for level / active low. The touch interrupt (GSI 34, level, low) and the
   I2C controller interrupt (IRQ 7, level, low, shared) cannot work until
   this exists. The notes said "interrupts (GSI 34) are TODO" as if it
   were driver work.
2. **xhcid polling is hard-coded** (`get_int_method`: `if true { return
   Polling }`, an upstream TODO). The controller has MSI and pcid can
   allocate it. The interrupt path in the reactor has never run.
3. **The firmware is left in legacy mode.** acpid never writes ACPI_ENABLE,
   has no SCI handler and no GPE dispatch; EC events are polled every
   200 ms. Power button, battery and thermal events all depend on this.
4. **Bluetooth was not in any plan.** The controller is there: USB port 6,
   Marvell `1286:204B`, standard HCI class `E0/01/01`. It appears only
   after `mrvl8897d` has loaded the combo firmware. Redox has no Bluetooth
   stack at all.
5. **Bluetooth audio needs audio plumbing that does not exist.** `audiod`
   opens one fixed `/scheme/audiohw` at start. There is no second sink and
   no switching. xhcid has no isochronous transfers (needed only for
   headset-microphone audio, not for music).
6. **Two GPU plans contradict each other.** `MESA-PORT.md` plans a small
   Rust driver using the DRM ioctl path that already exists in
   `driver-graphics` and relibc. `SP3-GPU-HANDOFF.md` chose the LinuxKPI
   route and a new `/scheme/drm/card0`. §6 reconciles them.
7. **GPU memory.** GEM needs thousands of individual pages with known
   physical addresses, mapped into client processes. `common::dma` only
   hands out physically contiguous blocks, and an 8 MiB block already
   failed during the Wi-Fi work. Nothing in the notes covers this.
8. **The kernel lost-wakeup bug is still open** and every driver so far
   works around it by not sleeping. A GPU driver full of work queues and
   timers, and any battery-friendly design, need the root cause fixed.
9. **No power management at all:** the kernel idles with `hlt` only, there
   is no battery reading, no power button, and the SP3 has no S3 (Linux
   logs "Low-power S0 idle used by default"), so "sleep" has to be
   designed, not just enabled.
10. **No install path.** The system only runs live from RAM. linux-host is on
    the internal SSD and is the Linux reference, so installing needs a
    partitioning decision from the user.
11. **Small things nobody owns:** Redox does not answer ping; SSH host keys
    are regenerated every live boot; relibc `todo_skip!` log spam; the
    Wi-Fi card cannot be restarted without a reboot.

## 3. Workstream A: interrupts and the platform base

Do this first. It unblocks battery life, touch, audio, GPU and Bluetooth
latency, and it is mostly testable in QEMU.

Interrupt map from Linux (2026-11-11): one IOAPIC, GSI 0–39. IRQ 7 =
both I2C controllers (shared), 9 = ACPI SCI, 18 = SMBus, 28 = `MSHW0030`
(second I2C HID device), 34 = N-trig touch. xHCI, AHCI, i915, both HDA
controllers, MEI and the Wi-Fi card all use MSI.

| Step | What | Test | Effort |
|---|---|---|---|
| A1 | **Kernel: GSI interrupts.** Extend the irq scheme so a driver can open any GSI with trigger and polarity (for example `/scheme/irq/gsi-34?level,low`). Allocate a vector, program the IOAPIC entry, mask on delivery for level-triggered lines, unmask on acknowledge. Allow several openers of one line (IRQ 7 is shared by both I2C controllers). Print the IOAPIC entry count at boot and confirm it covers GSI 34 on the SP3. Ships as a kernel patch file like the others. **Done in QEMU 2026-11-12** (`recipes/core/kernel/gsi-irq-scheme.patch`): `/scheme/irq/gsi-N?level|edge,low|high` (default level,low); GSIs that are legacy IRQs return the legacy handle; IOAPICs are recorded even when the 8259 stays in charge (PCAT, QEMU and probably the SP3); shared routes are reference-counted; the redirection index limit is 120, not 24; also fixes the IDT `set_reserved` double shift that lost IPI and MSI vector reservations. Test: `pciprobe --edu-irq` with `-device edu` passes. SP3 check comes with A6. | QEMU (a level-triggered device), then SP3 | 1–2 weeks |
| A2 | **Kernel: lost wakeup root cause.** Reproduce with `futex-stress` and `hubtest.sh`, trace timer arming against context switch. Remove the workarounds only after a week of clean runs. | QEMU | unknown; time-box 1 week, then keep workarounds |
| A3 | **xhcid on MSI.** Remove the forced polling, make the event-ring acknowledge path work, keep polling as a fallback flag. Expect the busy core to go away. **Done 2026-11-12, verified on the SP3** (base `604caa0f`): MSI reactor with a 5/100 ms timer for late waiters; the full 64-bit ERDP write with EHB (a low-dword-only write is ignored by Lynx Point, so only one MSI came), EINT and IP cleared each wakeup. Idle xhcid <0.1 s CPU (was one full core); the stick reads 22 MB/s. `/etc/xhcid-polling` restores polling. | QEMU `multitest.sh`, then SP3 | 1 week |
| A4 | **acpid: ACPI mode and SCI.** ACPI_ENABLE at start is done (2026-11-11). Still to do: handle the SCI (IRQ 9): PM1 status (power button), GPE dispatch to `_Lxx`/`_Exx`, EC GPE `0x38` in place of the 200 ms poll. `_INI`/`_REG` now run (base `49cf961a`, `08ecad6f`). The lid still gives no EC event under Redox: see SP3-HANDOFF.md 2026-11-12. **SCI done 2026-11-12, on the SP3** (base `4633759b`, `da157742`, `7198a576`): acpid opens IRQ 9 and handles PM1 power button (logged only, acting on it is B3), the EC GPE 0x38 (-> `_Qxx`) and `\_GPE._Lxx/_Exx`; enabled once the namespace has PCI access. AML `Notify` no longer aborts methods (EC `_REG(3,1)` and `ALSD._STA` now complete) and is queued for the OS. The EC still raises no lid event. | SP3 only (QEMU for the generic path) | 1–2 weeks |
| A5 | **acpid: device resources.** Parse `_CRS` (memory, interrupt, I2C address) and expose it, so `i2chidd` stops hard-coding `0xFE105000` / `0x60` / GSI 34. Fix whatever makes `I2C1._PS0` fail with "Invalid argument". | SP3 | 1 week |
| A6 | **i2chidd on interrupts.** Wait on GSI 34 instead of polling; use the controller interrupt (IRQ 7) inside transfers instead of spinning. **Done 2026-11-12, verified on the SP3** (base `649615b6`): GSI 34 routed, touch and pen normal, idle 0.6% CPU (was ~20%, and 84% in the first interrupt build because of a lost first interrupt). | SP3 | days, after A1 |
| A7 | **Kernel idle.** Deeper C-states with `mwait` (from `_CST`), measured with the battery numbers from B2. | SP3 | 1 week, optional until battery matters |

Open risk: A3 touches the driver that took the most debugging so far. Keep
the polling build flashable until MSI has survived the reboot and hot-plug
tests.

## 4. Workstream B: power, lid, buttons, install

| Step | What | Notes |
|---|---|---|
| B1 | **Lid source: answered 2026-11-11.** Under Linux the lid comes through the EC: GPE `0x38` fires on close and on open and `LID0` changes state (`sp3-logs/linux-lid-irq-bt-2026-11-11.txt`). So `_Q36`/`_Q37` are the right path. The DSDT has no EC "enable events" step. The 2026-11-11 Redox test could not tell "no event" from "acpid ran the query and it failed silently" (failures were logged at debug level). acpid now enables ACPI mode at start and logs every EC query and failure (base, 2026-11-11). **Next: boot that image, close the cover, read `EC event` lines in the log.** | Needs the user at the SP3 under Redox. |
| B2 | **Battery and AC.** Evaluate `BAT0._BST/_BIX` and `AC0._PSR` through acpid; a `/scheme/power` (or a file under `/scheme/acpi`) with percent, state, rate; notifications from EC events once A4 works. | Gives the numbers to judge A3, A6 and A7 by. |
| B3 | **Power and volume buttons. Done 2026-11-15:** all side buttons arrive as EC notifications (Notify VGBI: 0xC0-0xC7), not GPIO. acpid shuts down on power and sends volume up/down and Windows (Super) key events to inputd; Orbital adjusts /scheme/audio/volume and shows its volume bar. | |
| B4 | **Shutdown.** ~~Test plain `shutdown` (S5).~~ Done: the user confirmed 2026-11-12 that `shutdown` powers the SP3 off. | Done. |
| B5 | **"Sleep".** The SP3 has no S3. Realistic first version: panel and backlight off, Wi-Fi power save, USB selective suspend off, CPUs in the deepest C-state, wake on power button or cover. | After A4, A7, B1. |
| B6 | **Install to the SSD.** Put `usbscsid` in the initfs or add an installer that writes a RedoxFS partition; decide the layout with the user because linux-host lives there. Persistent SSH host keys come with it. | Ask the user before touching the SSD. |
| B7 | **Brightness keys** on the Type Cover → `backlight +N/-N`. | Small. |

## 5. Workstream C: Bluetooth (audio, HID, gamepads)

### Facts (measured 2026-11-11)

- Controller: USB port 6, "Marvell Bluetooth and Wireless LAN Composite
  Device", `1286:204B`, class `E0/01/01` (standard HCI over USB).
- Endpoints: interrupt IN `0x83` (events), bulk IN `0x84` / OUT `0x04`
  (ACL data), isochronous `0x85` / `0x05` with alternate settings (SCO).
- It enumerates only after `mrvl8897d` downloads `pcie8897_uapsta.bin`, so
  Bluetooth depends on the Wi-Fi driver having started, even with no Wi-Fi
  network configured. Today `mrvl8897d` exits early in that case.
- The controller reports HCI version 8 (Bluetooth 4.2), manufacturer 72
  (Marvell), dual mode: classic (BR/EDR) and Low Energy, central and
  peripheral roles (Linux `bluetoothctl show`, 2026-11-11).

### What each goal needs

| Goal | Protocols | Notes |
|---|---|---|
| Headphones / speakers | Classic: L2CAP, SDP, AVDTP, A2DP source, SBC encoder | Runs on ACL data; no isochronous USB needed |
| Volume / play keys | AVRCP | Optional, after A2DP |
| Headset microphone | HFP + SCO | Needs isochronous transfers in xhcid; defer |
| Keyboards, mice, most gamepads | Classic HID (HIDP over L2CAP) | DualShock 4, Switch Pro, 8BitDo, older Xbox One S firmware |
| Newer Xbox pads, BLE mice / keyboards | LE: ATT/GATT, SMP pairing, HID over GATT | |

### Design

```
btusbd      USB transport: claims class E0/01/01, serves raw HCI packets
            (commands, events, ACL) as /scheme/bt.hci0
bthostd     host stack: controller init, discovery, pairing and stored
            keys, L2CAP, SDP; serves connections to profile daemons
bthidd      HID host: feeds reports to the existing hidinput crate, so
            keyboards, mice and gamepads reach inputd exactly as USB ones do
bta2dpd     A2DP source: appears as an audio sink for audiod
btctl       scan / pair / connect / forget from the shell
```

Pairing keys go in `/etc/bluetooth`, mode 600, never logged, same rule as
the Wi-Fi PMK.

### Stack source (decide in C1)

GPL is out, which rules out BlueZ. Candidates, **licences to be verified
from the source headers when pinned, with a PROVENANCE file as was done
for MLAN**:

- **Own Rust host for classic**, written from the public Bluetooth Core
  Specification, with the NetBSD stack (`netbt`, `bthidev`, `bta2dpd` and
  its SBC encoder; believed BSD-2) as behavioural reference. The classic
  subset needed (HCI, L2CAP basic mode, SDP client, HIDP, AVDTP) is
  moderate in size and fits Redox's scheme model without a porting layer.
- **TrouBLE** (Embassy's Rust LE host, built on `bt-hci`; believed
  MIT/Apache) for the LE half. Check that central role, GATT client and
  pairing are complete enough, and what it takes to run it on std.
- **Pigweed Sapphire** (Fuchsia's dual-mode host in C++, Bluetooth SIG
  qualified; believed Apache-2.0) as the fallback if a home-grown classic
  host proves unreliable. It brings L2CAP, SDP, SM, GAP, GATT and SCO but
  no A2DP or HID profile, and needs its async dispatcher ported.

Recommendation: own Rust classic host first, because gamepads and
headphones are both classic; add LE through TrouBLE afterwards.

**Decided 2026-11-14: own classic host + TrouBLE 0.8 for LE, both in
`drivers/bluetooth/bthost` (base repo).** As built:

```
btusbd   USB transport (control = commands, interrupt IN = events, bulk =
         ACL; ACL writes on their own thread) + the daemon: one host thread
         polls the TrouBLE runner, the classic dispatcher, every btctl
         command and every HID session; serves /scheme/bluetooth/ctl.
         Spawned by xhcid for E0/01/01; starts the stack only if
         /etc/bluetooth/autostart exists. Test modes: --le-scan, --le-hid,
         --classic inquiry|sdp|pair|loopback|listen.
bthost   mux.rs      one controller, two hosts: controller-wide setup once,
                     TrouBLE's reset/event-mask/host-buffer commands
                     answered by the mux, completions routed by opcode,
                     events/ACL by connection handle, LE buffer share
         le.rs       TrouBLE over the mux (bt-hci Transport), LE scan,
                     HID over GATT session (Just Works)
         classic/    HCI connect/auth/encrypt, SSP Just Works, link keys
                     (/etc/bluetooth/link_keys, 600, never logged), L2CAP
                     basic mode, SDP client, HID (PSM 0x11/0x13)
         time.rs     embassy-time driver for std
btctl    status | list | scan | le-scan | pair | connect | le-connect |
         disconnect | forget | discoverable
```

Status 2026-11-15: **classic works end to end.** The blocker was xhcid sending
SET_INTERFACE(0, alt 0) (Linux never does): the Marvell then NAKed every
bulk OUT. Now: HCI loopback 12/300/1021 bytes; SDP query of the dev PC
returns its 14 service records; `btctl pair` does SSP Just Works with BlueZ,
stores the link key (/etc/bluetooth/link_keys, 0600) and reconnects with it.
TrouBLE scans; LE connect/GATT HID untested because the SP3 cannot hear the
Nano 33 BLE peer (the PC hears it at -79..-91 dBm). The daemon is opt-in
(/etc/bluetooth/autostart); for test runs use one long-running daemon and
btctl (a killed daemon's scheme name stays taken: BTUSBD_SCHEME /
BTCTL_SCHEME pick another).

**Classic HID works (2026-11-15):** a Microsoft Sculpt Comfort Mouse
(02:00:00:00:00:04) pairs with `btctl pair` (SSP, key type 4, encrypted),
its 352-byte report descriptor comes from SDP, and through hidinput the
pointer, buttons, scroll wheel and the Windows-key touch strip all work in
Orbital. LE: FootJoystick pairs and delivers reports, but reconnecting with
the stored LE bond still fails (MIC failure at the peer), see the commit log.

### Milestones

| Step | What | Depends on | Effort |
|---|---|---|---|
| C0 | `mrvl8897d` loads firmware even with no network configured; xhcid `drivers.toml` entry for class `E0/01/01` | — | days |
| C1 | `btusbd` + HCI bring-up: reset, read address and features, inquiry and LE scan list real devices. **Decision point** on the stack source. **Done; decided (see above).** | C0 | 1 week |
| C2 | Classic link: connect, Secure Simple Pairing, stored link keys, L2CAP, SDP query | C1 | 2–3 weeks |
| C3 | Classic HID through `hidinput`: a keyboard or mouse, then gamepads. Gamepad mapping already exists in `hidinput` for USB; add per-pad quirks only where a pad needs one. | C2 | 1–2 weeks |
| C4 | **Done 2026-11-15:** audiod routes its mix to /scheme/audio/sink while btusbd streams (speakers get silence; back to speakers when the stream ends). Before: | Audio prerequisites: `audiod` can start without `ihdad`, can list sinks and switch between them | D1 helps but is not required | 1 week |
| C5 | **Working 2026-11-15: user-verified clean stereo on Motorola headphones (02:00:00:00:00:03), and against the dev PC (BlueZ/PipeWire sink):** own SBC encoder (matches ffmpeg's, 69 dB on test tones), AVDTP initiator, RTP pacing, suspend after 3 s idle; `btctl pair ADDR` then `btctl a2dp ADDR`. Auto-reconnect of remembered sinks (/etc/bluetooth/a2dp) verified after a reboot; SDP server, AVRCP target (buttons -> media keys) and sink-initiated A2DP written, not yet verified. Open: AVRCP absolute volume, 48 kHz-only sinks, a warm reboot with headphones connected hung once (cold boot needed). Plan was: | A2DP source with SBC to a headphone; then AVRCP volume | C2, C4 | 2–3 weeks |
| C6 | LE: scan, connect, pairing, GATT client, HID over GATT | C1 | 2–4 weeks |
| C7 | Headset microphone (HFP/SCO) | isochronous in xhcid | later, optional |

Risks: Wi-Fi and Bluetooth share one radio and one firmware; coexistence
is the firmware's job but throughput may drop. A Wi-Fi card reset (E3)
also drops Bluetooth. xhcid's 1–5 ms polling naps add latency until A3.

## 6. Workstream D: audio, and Workstream G: GPU

### D. Audio

| Step | What |
|---|---|
| D1 | **Done 2026-11-15.** Make `ihdad` survive the ALC288: the Linux codec dump in `sp3-logs/` gives the widget graph and pin configuration (speaker `0x14`, headphone `0x21`, internal mic `0x12`, mic `0x18`). Find where widget enumeration stalls; likely a command with no response and no timeout. |
| D2 | Interrupt-driven `ihdad` (MSI), jack sense through unsolicited responses, speaker / headphone switching. |
| D3 | Microphone capture; DisplayPort audio (`8086:0A0C`) only once the GPU driver exists. |

### G. GPU: one plan

Decision recorded 2026-11-10: the LinuxKPI route (drm-kmod i915, MIT, on
FreeBSD LinuxKPI, BSD-2, on our compat layer). `MESA-PORT.md`'s small Rust
driver is now the **fallback**, not a parallel plan. What carries over from
`MESA-PORT.md` unchanged: the list of ioctls crocus needs, the relocation
and syncobj requirements, and the privileged-batch caveat.

Corrections to the handoff:

- **Use the existing DRM ioctl path** (`driver-graphics/src/ioctl`, relibc
  `sys_ioctl/redox/drm.rs`) and extend it with the i915 ioctls, rather
  than inventing `/scheme/drm/card0`. libdrm is already ported against it.
- **Display ownership:** `vesad` owns the GOP framebuffer today. Either
  i915 stays render-only at first (no modeset, `vesad` keeps scanout, GL
  frames are copied into Orbital windows), or i915's KMS is wrapped as a
  `driver-graphics` display driver and replaces `vesad`. Start render-only.

Missing pieces to add to the shim plan, in the order they will bite:

| Step | What | Test |
|---|---|---|
| G1 | **Done 2026-11-12:** all 394 files (drm, i915, TTM, LinuxKPI runtime) compile; `link.sh` lists 490 undefined symbols in `backend-symbols.txt` | host |
| G2 | **Core done 2026-11-12** (sync, callout, taskqueue, threads, newbus, uma; lkpi-test 200 stress rounds clean on QEMU). Rest, working down `backend-symbols.txt`: malloc, locks, sleep / wakeup, callout, taskqueue, time, mini newbus, pcid, physmap, own dma-fence/dma-resv. Needs A2 or it inherits the lost-wakeup bug. | QEMU unit tests without a GPU |
| G3 | **Page allocator.** A way to get many single pages with physical addresses and no contiguity requirement, and to map them into another process. Probably a kernel or `memory` scheme addition. Without it GEM cannot work. | QEMU |
| G4 | First hardware milestone: i915 probe, forcewake, register reads | SP3 (Haswell, no firmware needed); gpu-host needs `force_probe` and DMC firmware |
| G5 | GEM and the ring: GGTT, legacy ring submission, one hand-built batch; MSI for completion. **Go / no-go:** if this is not reached after roughly six weeks of shim work, switch to the `MESA-PORT.md` spike. | SP3 only |
| G6 | uAPI: the i915 ioctls through the DRM path, buffer mmap into clients, PRIME fd passing, syncobjs. Stub `sync_file` (the Linux header is GPL-only; crocus uses syncobjs). Skip `GEM_USERPTR`. Keep the MIT command parser so clients are isolated. | SP3 |
| G7 | Mesa: build crocus, teach the `redox` EGL platform to open the render node and present with a CPU copy | SP3; `gears` then a GL conformance subset |
| G8 | Zero-copy scanout and page flip through i915 KMS, backlight through the driver, external DisplayPort, `hasvk` Vulkan | later |

gpu-host (Alder Lake in a nested VM, vIOMMU now set to virtio) is for G1–G3
and for exercising the shim on a second chip. Everything Haswell-specific
is tested on the SP3. The Proxmox host stays off limits.

## 7. Workstream E: networking, and F: desktop completeness

| Step | What |
|---|---|
| E1 | netstack switches adapter at runtime (Ethernet unplugged → Wi-Fi, and back); adapter hotplug |
| E2 | Wi-Fi reconnect after signal loss or AP restart; rescan; 5 GHz in scans |
| E3 | Card reset through the root port link-disable bit (`00:1c.0`, Link Control bit 4) so the driver can restart without a reboot |
| E4 | Answer ICMP echo; keep SSH host keys across boots (with B6) |
| E5 | Clean the debug leftovers in `shim/redox_moal.c` |
| F1 | Multitouch and pen pressure: needs an Orbital / inputd protocol first |
| F2 | Tablet use: on-screen keyboard, rotation (needs the sensor hub; identify `MSHW0005/6/9/27/29` first), HiDPI scaling at 2160×1440 |
| F3 | Status in the desktop: battery, Wi-Fi, Bluetooth, volume, brightness |
| F4 | Quiet the relibc `todo_skip!` log spam |
| F5 | Cameras (UVC, USB ports 7 and 8): optional, needs isochronous transfers |
| E6 | Remote syslog: done 2026-11-13 (netlogd -> tools/sp3/netlog-recv.py, ~/sp3-logs) |
| E7 | **USB stick as the root disk** (after the GPU work is stable, per the user): xhcid + usbscsid in the initfs, non-live boot mounting RedoxFS from the stick (frees the ~1 GB live image from RAM, persistent logs/config/host keys), A/B OS partitions so network flashing writes the inactive one. Redox has no swap/zram (kernel has no page eviction), so this is the RAM win.<br>**SD card option (measured 2026-11-14):** the SP3's internal microSD reader is a Realtek USB 3 reader (`0bda:0307`, xHCI port 13, SuperSpeed); the firmware cannot boot from it, so bootloader/kernel/initfs stay on the stick or the SSD's ESP and only RedoxFS root goes on the card. User's 64 GB card: on Linux (PC) 46.7 MB/s read, 23.3 MB/s write, 1311 random-4K-read IOPS, 381 synced random-4K-write IOPS; on Redox/SP3 41–44 MB/s sequential read (≥1 MiB requests) vs the SanDisk stick's 123 MB/s. 4 KiB requests run at ~540 (SD) / ~660 (stick) per second on Redox, i.e. ~1.5 ms per SCSI command: small I/O is bound by the usbscsid↔xhcid round trip, not the medium — worth optimising before choosing. Needed fixes (done): TEST UNIT READY media polling, READ(10)/WRITE(10), 256-TRB rings, block count off-by-one. **Redox writes (after the xhcid multi-TRB fix, all verified by read-back):** raw 1 GiB sustained 21.9 MB/s (Linux 23.3), short bursts 34–36 MB/s, 4 KiB requests ~490/s; raw sequential read 44 MB/s. **RedoxFS on the card** (formatted 2026-11-14, user OK'd): 1 GiB file write 67 s (~16 MB/s), read 24 MB/s; 500 × 4 KiB files: +80 ms per file create and +18 ms per file read over the same loop on /tmp (RAM). Verdict: usable as a root partition for read-mostly use; small-file writes are slow (RedoxFS commit per write × ~1.5 ms per USB storage command), so optimise the usbscsid↔xhcid round trip before relying on it. Found on the way: xhcid chained TRBs all pointed at the buffer start, corrupting every USB storage transfer over 64 KiB (fixed 99bd821f). |

## 8. Suggested order

1. **A1, A3, A4** (interrupts and ACPI mode): everything else gets easier
   and the battery stops draining on two polling loops.
2. **C0, C1** (Bluetooth controller up): cheap, and it settles the stack
   decision early.
3. **B2, B4, A6** (battery numbers, shutdown, touch on interrupts).
4. **C2, C3** (Bluetooth HID and gamepads), with **G1, G2** on the host in
   between hardware sessions.
5. **D1, C4, C5** (internal audio, audio routing, Bluetooth audio).
6. **G3 → G7** (3D), the longest stretch.
7. **B5, B6, C6, E, F** as they become the most annoying thing left.

What needs the user rather than code: B1 (closing the cover once under
the new Redox image), B6 (how to share the SSD with linux-host), and pairing tests in C2–C6
(the devices to pair).

## 9. Stale statements in the older notes

- `SP3-HANDOFF.md`, "Current status" and "Open issues" 7–8: written
  2026-11-09. Wi-Fi, touch and backlight now work; see the dated sections
  at its end.
- `SURFACE-PRO3.md`: still lists Wi-Fi as "not done" and the touch screen
  as USB. It is an I2C device, and both work.
- `SP3-WIFI-GPU.md`: "netstack uses only the first adapter" and "not
  started at boot" are fixed. Its GPU table recommends the small route;
  the LinuxKPI route was chosen afterwards.
- `SP3-GPU-HANDOFF.md`: the hardware checklist at the top is done (results
  in `SP3-HANDOFF.md`, 2026-11-11). The Wi-Fi address is `.121`, not
  `.125`.
- `MESA-PORT.md`: its milestones 1–4 are now the fallback plan (§6).

## Networking failover — DONE 2026-11-15 (verified on the SP3)

- netstack uses every `network.*` adapter at once (wired `ethN`, Wi-Fi
  `wlanN`, names kept per MAC), rescans every 2 s (hot-plug), drops
  adapters that vanish or keep failing. Routes: link up > longest prefix
  > metric (eth 100, wlan 600); replies stay on their interface.
- Drivers report carrier in `/scheme/network.*/link` (axged, e1000d,
  mrvl8897d); a replugged adapter re-registers as NAME-2.. when the dead
  driver's name is still taken.
- dhcpd -d: per-interface leases, re-DHCP when a link returns, renewals;
  DHCP broadcasts leave only through their own interface.
- Kernel: calls to a scheme whose daemon died fail with ENODEV instead of
  hanging forever (was the `ifconfig` hang after unplugging the dongle).
- netstack no longer spins: listening TCP sockets reported readable all
  the time (sshd + netstack ~70% CPU).
- Hardware test: eth0 .234 + wlan0 .121 at boot; cable pull -> eth0 down,
  ssh over Wi-Fi throughout; dongle pull/replug -> eth0 back with .234.
- net-guard (`/usr/lib/net-guard.sh`): network experiments roll back by
  themselves (see SP3-HANDOFF.md).
Open: Wi-Fi does not re-associate after a drop (mrvl8897d reports link
down only); fixed DHCP leases for both MACs are still a user-side task.
