# Mesa / GPU acceleration on Redox for the Surface Pro 3

Status as of 2026-11-06. Private fork, not for upstream (Redox AI policy).

## What already exists

| Layer | State | Where |
|---|---|---|
| Mesa | **Ported**, 24.0.8 + ~25 Redox commits | `gitlab.redox-os.org/redox-os/mesa` branch `redox-24.0`, recipe `recipes/libs/mesa` |
| Mesa drivers | **CPU only**: llvmpipe (`swrast`), OSMesa, lavapipe Vulkan | `-Dgallium-drivers=swrast -Dvulkan-drivers=swrast` |
| EGL | `redox` platform drawing into Orbital windows | Mesa fork, `EGL_KHR_platform_redox` |
| libdrm | Ported (2.4.125), all GPU vendor parts disabled | `recipes/libs/libdrm` |
| Kernel DRM uAPI | **KMS + dumb buffers + PRIME import only** | `base/drivers/graphics/driver-graphics/src/ioctl`, relibc `src/header/sys_ioctl/redox/drm.rs` |
| GPU drivers | Display only: `ihdgd` (Kaby Lake+), `virtio-gpud` (2D), `vesad` | `base/drivers/graphics` |

This fork's SP3 image now includes `mesa`, `mesa-glu`, `gears` and `osdemo`. `gears`
renders correctly with llvmpipe under QEMU. Speed on the real SP3 (2 cores / 4 threads,
AVX2) hasn't been measured.

## What hardware acceleration on the SP3 needs

SP3 GPU: Haswell GT2/GT3 (`8086:0A16`, `0A1E`, `0A26`). The Mesa drivers already exist
in the 24.0 tree and are MIT licensed:

* **crocus** (Gallium, Gen4-7.5) for OpenGL: GLSL 4.60 on Haswell. About 30k lines, plus
  `src/intel/{common,dev,compiler}`. No LLVM needed (Intel has its own compiler).
* **hasvk** (Vulkan, Gen7-8): about 42k lines. Later.

Mesa itself is the easy part. The blocker is that Redox has **no GPU render driver and no
render uAPI**. Every hardware Mesa driver assumes a kernel GPU driver exposing the i915 GEM
interface. crocus alone uses these ioctls:

```
GEM_CREATE GEM_CLOSE GEM_MMAP GEM_MMAP_OFFSET GEM_MMAP_GTT GEM_SET_DOMAIN GEM_SET_CACHING
GEM_SET_TILING GEM_GET_TILING GEM_BUSY GEM_WAIT GEM_MADVISE GEM_USERPTR GEM_GET_APERTURE
GEM_EXECBUFFER2 (with relocations: NO_RELOC + HANDLE_LUT) GEM_CONTEXT_CREATE/DESTROY
GETPARAM QUERY REG_READ GET_RESET_STATS GEM_FLINK/GEM_OPEN
SYNCOBJ_CREATE/DESTROY/WAIT/HANDLE_TO_FD/FD_TO_HANDLE  PRIME_HANDLE_TO_FD/FD_TO_HANDLE
```

Notable requirements:
* **Relocations:** crocus doesn't softpin, so the driver must patch addresses in batch
  buffers (`drm_i915_gem_relocation_entry`).
* **Syncobjs** are crocus's fence primitive.
* **Privileged register writes:** crocus emits `MI_LOAD_REGISTER_IMM` (for example
  `GEN7_SO_WRITE_OFFSET` for transform feedback). On Haswell, unprivileged batches can't
  do that. Linux validates batches with its command parser, then runs them privileged.
  A first Redox driver would run all batches privileged, so there's **no isolation
  between GL clients**.

### Upstream Redox's own direction

Redox issue #1553 plans to reuse Linux GPU drivers by running a Linux VM with PCI
passthrough and patching libdrm to talk to it. That needs a Redox hypervisor (Revirt-U,
not done) and an IOMMU. It also depends on CPU model: VT-d exists on the SP3 i5/i7 but not
the i3. Nothing exists yet to build on, and it would run GPL Linux i915.

## Porting references (all non-GPL)

* FreeBSD `drm-kmod` i915 (Linux i915 code on LinuxKPI). The relevant files are **MIT**:
  `gem/i915_gem_execbuffer.c`, `gt/intel_ring_submission.c` (Gen7 legacy ring submission),
  `gt/intel_gtt.c`, `i915_cmd_parser.c`, `intel_uncore.c` (forcewake). They're references
  for behaviour and register sequences. Rust code would be written fresh.
* Intel's public Haswell PRMs ("Intel Graphics Developer's Reference Manuals, Haswell"),
  vol. 2 (command reference), 5 (memory views and GTT) and 7 (3D media GPGPU).
* Mesa `src/intel/` for exactly which uAPI fields and params userspace reads.

## Plan

| # | Milestone | Where | Rough size | Testable in QEMU? |
|---|---|---|---|---|
| 0 | Software Mesa in the SP3 image | config | done | yes (done) |
| 1 | **Go/no-go spike:** `hswgpud` claims the Haswell PCI device (vesad keeps the GOP display). It maps MMIO, handles forcewake, writes GGTT PTEs, brings up the RCS ring, and runs one hand-written batch (`MI_STORE_DATA_IMM` + `MI_USER_INTERRUPT`) into a buffer, then reads the value back. | base | ~1-2k lines Rust | **no**, SP3 only |
| 2 | GEM objects + CPU mmap (Haswell has LLC, so coherent and no clflush), GETPARAM, contexts (`MI_SET_CONTEXT`), execbuffer2 with relocations, seqno/IRQ completion, syncobjs, GPU hang reset | base | ~8-12k lines | no |
| 3 | Render uAPI plumbing: driver-private ioctl hook in `driver-graphics` (or a separate render scheme), BO mmap through the scheme, and relibc marshalling for ~30 ioctls. execbuffer2 has nested pointer arrays (objects, relocations, fences) | base + relibc fork | ~2k lines | partly (unit tests) |
| 4 | Mesa: build `crocus` for Redox; teach pipe-loader/EGL `redox` platform to open the render device and present a rendered BO into the Orbital window (CPU copy at first) | mesa fork | ~1-3k lines | no |
| 5 | Later: `ihdgd` Haswell display for zero-copy scanout; command parser for client isolation; `hasvk` Vulkan | | | |

Milestones 1-4 are multi-month work for one experienced developer. Most of the risk is in
1 and 2, and **none of it can be emulated**: QEMU has no Haswell GPU model. Every step has
to be tested on the SP3, which has no serial port, so the dev loop needs logs over the
network (`axged`) or to disk.

Forks this adds to maintain against moving upstreams: relibc (ioctl table) and Mesa
(already a Redox fork) on top of `base`.
