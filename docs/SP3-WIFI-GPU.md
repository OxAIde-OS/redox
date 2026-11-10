# Surface Pro 3: Wi-Fi and GPU options (2026-11-09)

Research notes for the two big missing drivers, including whether FreeBSD's
LinuxKPI approach helps. Rule for this port: no GPL code as a porting source.

## What the hardware reports (measured on the SP3)

Read with `pciprobe` (new, base `drivers/pciprobe`; read-only: config space
plus single 32-bit BAR reads; `pciprobe 0000--01--00.0 2:c44`).

**Wi-Fi** `0000:01:00.0` Marvell `11ab:2b38` rev 00, subsystem `045e:0001`.
BAR0 and BAR2 are 64-bit, 1 MiB each (`c0500000`, `c0400000`). Capabilities:
PM (0x40, in D0), MSI (0x50), PCIe (0x70). Firmware leaves memory decoding and
bus mastering on. BAR2+`0xC44`/`0xCF0` read 0: no Wi-Fi firmware is running
after a cold boot, so a driver must download `pcie8897_uapsta.bin` itself.

**GPU** `0000:00:02.0` Intel `8086:0a16` rev 0B (HD 4400, Haswell GT2 ULT),
subsystem `1414:0005`. BAR0 (registers + GTT) `c0000000` 4 MiB, BAR2 aperture
`b0000000` 256 MiB. GMCH control `0x209`: 32 MiB stolen memory at `ad200000`
(BDSM), 2 MiB GGTT. OpRegion (ASLS) at `abb33018`.

Display state left by the UEFI GOP (register offsets from Intel's public
Haswell PRM):

| Register | Value | Meaning |
|---|---|---|
| `PIPECONF_EDP` 0x7F008 | `c0000010` | eDP transcoder enabled |
| `TRANS_DDI_FUNC_CTL_EDP` 0x6F400 | `82200006` | eDP → DDI A, DP SST, x4 |
| `DDI_BUF_CTL_A` 0x64000 | `81000017` | DDI A enabled, 4 lanes |
| `HTOTAL/VTOTAL_EDP` | `090f086f` / `05c8059f` | 2160×1440, totals 2320×1481 (~206 MHz at 60 Hz) |
| `PIPESRC_A` 0x6001C | `086f059f` | pipe A 2160×1440 |
| `DSPACNTR` 0x70180 | `98000000` | primary plane on, 32 bpp XRGB |
| `DSPASTRIDE` / `DSPASURF` | `21c0` / `0` | stride 8640, surface at GGTT 0 (the GOP framebuffer vesad uses) |
| `PP_STATUS` 0xC7200 | `80000008` | panel power on |
| `BLC_PWM_CPU_CTL2/CTL` | `e0000000` / `03a903a9` | backlight PWM on, duty = max (100%) |

## FreeBSD LinuxKPI: what it is and what it buys us

`sys/compat/linuxkpi` (~33k lines of C in `src/`, 416 headers) implements
Linux kernel APIs (pci_driver, dma_alloc_coherent, workqueue, timers,
spinlock/mutex, idr/xarray, sk_buff, firmware loading, and mac80211/cfg80211
in `linux_80211*.c`) on top of FreeBSD kernel primitives. Linux drivers then
compile almost unchanged.

**Licensing.** LinuxKPI itself is BSD-2 (122 SPDX BSD-2 tags, 269 BSD
licence texts). The only GPL text is dual-licensed (`siphash` GPL-2.0 OR
BSD-3, `overflow.h` GPL-2.0 OR MIT, `net_dim.h` BSD-2 OR GPL-2.0). It does
**not** change the licence of the drivers built on it; it only lets FreeBSD
avoid importing GPL kernel code. So it helps exactly when the Linux driver is
itself non-GPL:

* drm-kmod (FreeBSD's Linux DRM port): 957 files MIT, 40 GPL-or-MIT, and ~20
  GPL-only files. GPL-only parts relevant to i915: `i915/intel_uncore_trace.c`
  (tracing), selftests, `sync_file.c`/`dma-fence-unwrap.c` (kept apart in
  `linuxkpi/gplv2/`), `drm_writeback.c`, `drm_hdcp_helper.c`. Only
  `i915_gem_execbuffer.c` includes a GPL-only header (`linux/sync_file.h`,
  explicit fence fds), which can be stubbed. **i915 is usable under MIT.**
* Wi-Fi via LinuxKPI covers mac80211 SoftMAC drivers: iwlwifi, rtw88/rtw89,
  mt76 (dual BSD/GPL or ISC). **mwifiex, the Linux driver for the SP3's
  88W8897, is GPL-2.0-only and FullMAC (cfg80211)**: LinuxKPI does not make it
  usable.

**Fit with Redox.** LinuxKPI's backend is FreeBSD kernel code (busdma,
callouts, taskqueues, `mtx`/`sx`, VM pages, ifnet/net80211). On Redox all of
that becomes userspace: pcid channel for config and BARs, `common::dma` for
coherent DMA (no IOMMU on the SP3, so physical = bus address), the irq scheme
or MSI for interrupts, threads for workqueues/timers, pthread locks. That is a
"LinuxKPI-on-Redox" library: the ~300 headers are mostly reusable as-is, the
~30 `src/*.c` files need Redox backends. Device-facing interfaces (DRM ioctls,
netdev) need a scheme protocol, since Redox schemes have no `ioctl`.

## GPU

Today: vesad scans out the GOP framebuffer at native resolution; no page
flipping/vsync, no backlight control, no 3D (Mesa is llvmpipe only).

| Step | Effort | Gain |
|---|---|---|
| 1. Backlight: write `BLC_PWM_CPU_CTL` duty (low 16 bits of 0x48254, max `0x3a9`) from a tiny Haswell display driver | days | brightness keys |
| 2. Page flip: point `DSPASURF` at a second buffer in GGTT, wait on vblank (`PIPEFRMCOUNT_A`/ISR) | ~1–2 weeks | tear-free orbital |
| 3. Full modeset (DDI/LCPLL/WRPLL/power wells), external DP | weeks–months | only needed for external displays; the GOP already set the panel |
| 4a. 3D, small route: own Rust "GEM" for Gen7.5 (GGTT-only BOs, render ring, `EXECBUFFER2`, contexts) exposing the i915 uAPI subset Mesa **crocus** (MIT, Gen4–7.5) needs | months | GL 4.x-class acceleration |
| 4b. 3D, LinuxKPI route: LinuxKPI-on-Redox + drm-kmod `i915` (MIT, ~280k lines in 301 files) + DRM core (92 files) + a DRM scheme | many months | full i915 incl. modeset, but huge surface on an immature base |

Recommendation: do 1 and 2 in a small `hswgd` (or teach `ihdgd` Haswell's
register layout for planes/backlight only, reusing the GOP mode), then decide
on 4a vs 4b. 4a keeps the code small and Rust; drm-kmod's i915 (MIT) and the
Haswell PRM are the references. Remember there is no GPU passthrough on the
build hosts: all GPU work is tested on the SP3 itself.

## Wi-Fi: driver status (mrvl8897d, base `drivers/net/mrvl8897d`)

The MLAN path is working on the SP3 (2026-11-09):

1. **Firmware download** (own Rust code, `src/fw.rs`): 723540 bytes in 2762
   blocks, 2.1 s, firmware ready `0xfedcba00`.
2. **MLAN with PCIe**: NXP's MLAN *including `mlan_pcie.c`* is available
   under BSD-3 from Fuchsia (`nxpfmac/mlan`, commit `2235f037`, OSRB-reviewed;
   see `mlan/PROVENANCE.md`). Vendored unmodified, compiled for `PCIE8897`
   + `STA_SUPPORT`. `shim/redox_moal.c` implements MLAN's OS callbacks
   (polled timers, pthread locks); `src/mlan.rs` provides BAR2 access and a
   chunked DMA arena below 4 GiB. Firmware init completes: firmware 15.1
   (release `0x150f4413`), 2x2, MAC `02:00:00:00:00:01`. Needed
   `indrstcfg = 0xffffffff`, `feature_control = FEATURE_CTRL_DEFAULT`, power
   save and auto deep sleep off.
3. **Scan** (`--scan`): 7 BSSs on 2.4 GHz. 5 GHz is not scanned yet.

4. **Connect** (`--connect SSID_FILE PMK_FILE`): firmware supplicant with a
   precomputed PMK (PBKDF2-SHA1(passphrase, SSID, 4096, 32)); associates
   and installs WPA2 keys on 2.4 and 5 GHz. Needed: `dev_cap_mask =
   0xffffffff` (else MLAN hides the firmware supplicant, 5 GHz, 11n/ac),
   stubs for `moal_tp_accounting*`, the target RSN element reduced to plain
   PSK (MLAN prefers PSK-SHA256, which this 2016 firmware cannot finish on
   WPA2/WPA3 transition APs), BSS_STOP on exit, retry with rescan on
   status 30.
5. **Data path**: RX via `moal_recv_packet` plus `DEFER_RX_WORK` ->
   `mlan_rx_process`; TX via `mlan_send_packet`. `--dhcp-test` gets a DHCP
   OFFER from the LAN router.
6. **Daemon** (`--daemon`): serves `network.wlan0`, interrupt driven (MSI),
   idles blocked. `--scheme-test` (a second process) gets a DHCP OFFER
   through the scheme.

Known limits:
* TX only works when MLAN downloaded the firmware in this boot. Firmware
  left running by an earlier session (or downloaded by `src/fw.rs`) gives
  commands and RX but never consumes TX descriptors; FUNC_SHUTDOWN and the
  CPU_INTR_RESET doorbell do not restart it. Run the driver once per boot.
* netstack uses only the first `network.*` scheme it finds at start, so the
  Wi-Fi link is not used by the system yet.

Test by hand over SSH: copy `stage/usr/lib/drivers/mrvl8897d` and
`pcie8897_uapsta.bin` (linux-firmware, Marvell redistributable licence) to
`/tmp`, plus the SSID and PMK files (mode 600, delete after), then
`/tmp/mrvl8897d --fw /tmp/pcie8897_uapsta.bin --connect /tmp/wifi.ssid
/tmp/wifi.pmk --dhcp-test` (or `--daemon`, then `--scheme-test`).

Next:
* netstack: pick the adapter by config / prefer wired, or support several
  adapters (needed to use Wi-Fi untethered).
* Start at boot: pcid config entry for `11ab:2b38`, a firmware package,
  and where the SSID/PMK live (e.g. `/etc/wifi/`, mode 600).
* Remove the polled leftovers and debug canaries in the shim.

## Wi-Fi

Redox has no 802.11 stack and no Wi-Fi driver. Options:

1. **88W8897 with NXP MLAN (BSD-3) + our own PCIe transport.** MLAN (Zephyr
   `hal_nxp/mcux/middleware/wifi_nxp/wifidriver`, ~74k lines, no GPL, no
   PCIe) is the FullMAC host-command layer: scan/join/keys/11n/11ac/WMM plus
   a wpa_supplicant interface. FullMAC means the firmware does MLME, so no
   SoftMAC 802.11 stack is needed; WPA2 needs wpa_supplicant (BSD). Missing:
   PCIe transport (firmware download, command/event mailbox, TX/RX descriptor
   rings, interrupts). Non-GPL facts for it: samjay22/MarvellW8897 (MIT,
   ~4k lines of its own code: `FirmwareProtocol`, `PciBars`, `Regs`,
   `Transport`, `MlanHost`). Caution: that project was developed alongside
   GPL mwifiex (its `nxp-mwifiex` submodule and
   `docs/MWIFIEX_PCIE_BRINGUP_SOURCE_NOTES.md` are GPL-derived), so treat its
   data-path code as facts to verify, not code to copy. FreeBSD `mwl`
   (88W8363) and `malo` (88W8335) are BSD-2 Marvell-written drivers of older
   chips: same host-command framing (`GET_HW_SPEC` = 0x0003 in both), useful
   for structure, but different rings and firmware APIs.
2. **USB Wi-Fi dongle** on the now-working USB stack, as was done for
   Ethernet (`axged` from FreeBSD `if_axge`). BSD drivers exist (FreeBSD
   `run`/`rtwn`, OpenBSD `urtwn`/`run`, ISC/BSD), but they are SoftMAC: they
   also need an 802.11 stack (FreeBSD net80211, BSD-2) and wpa_supplicant.
   More code than option 1 but no unknown hardware protocol.
3. **LinuxKPI-on-Redox + iwlwifi/rtw88/mt76**: only for a different radio
   (USB rtw88 dongle, for instance); it needs LinuxKPI 802.11, which itself
   sits on FreeBSD net80211. Largest option.

Recommendation: option 1 for the built-in card (now in progress, see above; the PCIe transport turned out to exist under BSD-3 in Fuchsia's copy of MLAN). First milestone, entirely
observable with `pciprobe`-style tooling: download the firmware over BAR2 and
see the ready signature (`0xfedcba00` at BAR2+`0xC44`/`0xCF0`, per the MIT
project), then `GET_HW_SPEC` round trip through MLAN.
