# IBM AC922 (POWER9 ppc64le + Tesla V100)

`nvidia_rs` builds and loads on ppc64le (ELF64, ELFv2, little-endian) from the
`power9/master` branch. Two platform facts shape the install on an AC922:

1. **4 KiB pages are required.** The driver's sysmem, DMA, USERD and UVM paths
   are 4 KiB-only today (`PAGE_SIZE = 0x1000`). The stock Ubuntu 22.04 ppc64el
   kernel is built with `CONFIG_PPC_64K_PAGES=y`; it cannot run the driver.
2. **The last NVIDIA userspace for ppc64le is 550.54.15 / CUDA 12.4.** There is
   no NVIDIA apt repository for ppc64el and no newer release. `nvidia_rs` accepts
   the 550 major (it negotiates on the R580 ABI path) and the installer reports
   `driver_version=550.54.15`. Build with `BUILD_BRIDGES=0` to use the driver's
   built-in UVM instead of the stock 550 `nvidia-uvm.ko` bridges.

## 1. Build and boot a 4 KiB kernel

On the AC922 (Ubuntu 22.04 ppc64el, as root):

```sh
sudo ./tools/ac922/build-4k-kernel.sh
# reboot and select the entry "5.15.225-ac922-4k" in GRUB/petitboot
getconf PAGESIZE   # must print 4096
```

The script fetches Ubuntu `linux 5.15.0-208.218` source from ports.ubuntu.com
(orig 194,969,557 B sha256 `4d7908da75ad…`, diff 14,707,523 B sha256
`1774000c39c6…`), starts from the stock config, switches `CONFIG_PPC_4K_PAGES=y`
/ `CONFIG_PPC_64K_PAGES` off (`CONFIG_PPC_PAGE_SHIFT=12`), sets
`LOCALVERSION="-ac922-4k"` (`5.15.225-ac922-4k`), builds `vmlinux modules`,
installs modules and the `/lib/modules/<release>/build` symlink, `/boot/vmlinux-*`,
initramfs and updates GRUB. 64K-only options (`PPC_VAS`, `PPC_SUBPAGE_PROT`,
`NX_COMPRESS_*`) drop out in `olddefconfig`; they are not needed for GPU work.

## 2. Install nvdriver (one command)

```sh
sudo ./tools/ac922/install-ac922.sh
```

It verifies 4096-byte pages and `/lib/modules/$(uname -r)/build`, installs build
dependencies and the pinned Rust toolchain with `rust-src`, stages `gv100.fw`
(from `NV_RS_GV100_FW=/path` or by extracting the cached x86_64 580.178.04
runfile locally), runs `install.sh` with `BUILD_BRIDGES=0 AUTOLOAD=1
MODPROBE_ARGS="driver_version=550.54.15 runtime_engines=1 pci_target=*"`, and
refreshes the initramfs. Reboot, then check `nvidia-smi` and
`cat /proc/modules | grep nvidia_rs`. Rollback: `sudo ./uninstall.sh`.

## Verified offline (22.12.2026)

- `make modules` + `tools/check_kernel_module.py` against the 4K kernel tree:
  passed, largest stack 1008 B, no memcpy/memset, no Altivec/VSX/FP.
- QEMU `-M pseries -cpu POWER9` with the built `vmlinux-5.15.225-ac922-4k`:
  `AT_PAGESZ = 0x1000`; `nvidia_rs.ko`, `nvidia_rs_modeset.ko` and
  `nvidia_rs_peermem.ko` load and unload cleanly (`/dev/nvidia-rsctl protocol 2`).
- Host Rust unit tests: `cargo test -p nv-rs-core --lib` 3603 passed / 0 failed.
