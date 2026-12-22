# Redox OS on NXP FRWY-LS1046A (Rev B)

Hardware bring-up notes and build/deploy workflow for the NXP FRWY-LS1046A
(`LS1046AE` SoC, quad Cortex-A72 @ 1.6 GHz, 4 GiB DDR4).

## Hardware & Memory Map

| Component | Details |
| --- | --- |
| SoC | NXP LS1046AE Rev1.0 (`4x Cortex-A72` @ 1600 MHz, Bus 600 MHz, CGA2 1400 MHz) |
| DRAM | 4 GiB DDR4 split across bank 0 (`0x8000_0000`, 2 GiB minus reserved tail) and bank 1 (`0x8_8000_0000`, 2 GiB; usable ~3,774 MiB) |
| Serial console | DUART0 `serial@21c0500` (`fsl,ns16550`, 8-bit registers, 300 MHz clock, 115200 8N1, GIC SPI 54 / virq 86) on a USB-UART adapter (set `LS1046A_CONSOLE` for the tools) |
| Interrupt controller | ARM GIC-400 (`0x1410000` GICD, `0x1420000` GICC, 256 IRQs) |
| Timers & SMP | ARM generic timer (`virq 27` virtual), PSCI 1.1 (`smc` conduit; supports `CPU_ON` and `SYSTEM_RESET` via `shutdown -r`) |
| SD / eMMC | Freescale eSDHC `mmc@1560000` (`fsl,ls1046a-esdhc`, big-endian 32-bit CCSR registers, 700 MHz CGA2/2 input clock, GIC SPI 62 / virq 94) |
| Firmware Ethernet (U-Boot) | FMan1 `fm1-mac5` (`1 Gbit` QSGMII RJ45) |

## SD Card Firmware & Partition Layout

SD boot firmware artifacts live in a local work directory (`$LS1046A_WORKDIR`, default `~/ls1046a`) (RCW `rcw_1600_sdboot.bin`,
TF-A `v2.14.1` BL2/BL31, U-Boot `v2026.10` with UEFI + FMan microcode `106.4.18`, and
upstream DTB `fsl-ls1046a-frwy.dtb` compiled from `u-boot/dts/upstream/src/arm64/freescale/fsl-ls1046a-frwy.dts`):

- Raw blocks `LBA 8..18432`: RCW + TF-A BL2 (`bl2_sd.pbl`), FIP (`fip.bin`: BL31 + U-Boot), U-Boot env (`mmc`), FMan microcode
- MBR partition 1 (`mmc 0:1`, `LBA 32768`, 256 MiB FAT32 ESP, type `0xef`):
  - `EFI/BOOT/BOOTAA64.EFI` (`bootloader.efi` for SD root, or `bootloader-live.efi` for live RAM disk)
  - `dtb/fsl-ls1046a-frwy.dtb` (with U-Boot `fdtfile=fsl-ls1046a-frwy.dtb` saved in env)
- MBR partition 2 (`mmc 0`, `LBA 0x88000` / sector `557056`, type `0x83`):
  - RedoxFS root partition image (`189 MiB` / `387,072` sectors extracted from `build/aarch64/ls1046a/harddrive.img`)

## Building

Board configuration: `config/aarch64/ls1046a.toml` (minimal + `bash` + `openssh`, `filesystem_size = 256`, `root:password`).

```bash
make all CONFIG_NAME=ls1046a
```

## Deploying & Booting via TFTP (No Card Swap)

From an already running Redox shell (`shutdown -r` uses PSCI reset) or after a board reset:

```bash
python3 tools/arm/ls1046a-deploy.py --reboot   # deploy SD-root bootloader.efi + RedoxFS and boot
python3 tools/arm/ls1046a-deploy.py --live     # deploy live-RAM bootloader-live.efi instead
```

Each stage transfers via U-Boot `tftpboot` over `fm1-mac5`, flashes `mmc 0:1` / `mmc 0`,
and verifies readback CRC32 before invoking `run distro_bootcmd`.

## Bring-Up Fixes

1. **`bootloader` (`src/arch/aarch64.rs`):** Extended `paging_create` beyond `0..8 GiB` to
   map all UEFI `memory_attribute_ranges` (including LS1046A bank 1 `0x8_8000_0000` where
   U-Boot loads `BOOTAA64.EFI` and `AREAS`) into both identity and `PHYS_OFFSET` tables.
2. **`kernel` (`src/dtb/serial.rs`, `src/devices/uart_16550.rs`, `src/devices/serial.rs`, `src/arch/aarch64/device/serial.rs`):**
   Added `fsl,ns16550` / 8-bit MMIO support (`MmioPtr<u8>`), `init_preserve_baud()` so
   300 MHz DUART keeps U-Boot's 115200 divisor, `enable_irq()`, and `raw_print` support.
3. **`kernel` (`src/dtb/mod.rs`):** Resolved `interrupt-parent` recursively across all DT
   ancestors (`Node::parent()` in `repnop/fdt` only steps one level, missing `/` -> GIC-400
   for `/soc/serial@21c0500` on SPI 54).
4. **`base` (`drivers/storage/sdhcid/`):** Added `fsl,ls1046a-esdhc` / `fsl,esdhc` support
   (32-bit big-endian CCSR access, `PROCTL[EMODE_LE]` + `DCR[SNOOP]` + 64B `WML`, `SYSCTL`
   clock divider + `SDSTB`/`INITA`, `HOSTVER` at `0xFC`, eSDHC error mask, chunked PIO with
   32-bit DMA RAM limit workaround, and `700 MHz` CGA2/2 clock override for U-Boot's 300 MHz
   FDT fixup).

## Status & Remaining Work

- Verified: UEFI boot (`bootloader-live.efi` and SD-root `bootloader.efi`), 4x Cortex-A72 SMP,
  3,774 MiB RAM, GIC-400, virtual timer, PSCI `CPU_ON` & `SYSTEM_RESET` (`shutdown -r`),
  DUART0 console R/W (`virq 86`), SD card R/W + persistence at 50 MHz via `disk.sdhci-1560000`,
  and DPAA1 / FMan Ethernet D1 (`dpaad` on `fm1-mac5`, QSGMII VSC8514 PHY `0x1d` @ 1000BASE-T full duplex,
  registered as `network.dpaa`, DHCP + ping + OpenSSH).
- Remaining work: DPAA1 D2 (QMan portal interrupt-driven RX + throughput benchmarks),
  DWC3 USB host controllers (`usb@2f00000..3100000`), PCIe Gen3 host controller.
