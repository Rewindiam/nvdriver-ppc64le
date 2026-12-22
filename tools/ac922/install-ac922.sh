#!/usr/bin/env bash
# One-command installer for nvdriver on IBM AC922 (POWER9 ppc64le, Tesla V100).
#
#   sudo ./tools/ac922/install-ac922.sh
#
# What it does on a clean Ubuntu 22.04 ppc64el host:
#   1. requires a 4 KiB-page kernel (the driver is 4K-only today) and the kernel
#      headers for the running kernel;
#   2. installs build dependencies and the pinned Rust toolchain (rust-src included);
#   3. stages gv100.fw from an existing 580.178.04 x86_64 runfile (cached) when the
#      file is not already in target/firmware/nvidia-rs/580.178.04/;
#   4. runs ./install.sh with the built-in UVM (BUILD_BRIDGES=0), autoload and the
#      550.x userspace version that is the last ppc64le release (550.54.15);
#   5. refreshes the initramfs. Reboot is left to the operator.
#
# Environment:
#   NV_RS_DRIVER_VERSION  userspace ABI to report (default 550.54.15)
#   NV_RS_GV100_FW        path to an existing gv100.fw (skips the .run download)
#   NV_RS_CACHE           download cache (default ~/.cache/nvdriver)
#   NV_RS_SKIP_DEPS=1     do not run apt-get (dependencies already present)
#   AUTOLOAD=0            trial install without stock blacklist (default 1)
set -euo pipefail

say() { printf '==> %s\n' "$*"; }
die() { printf 'ERROR: %s\n' "$*" >&2; exit 1; }

[ "$(uname -m)" = "ppc64le" ] || die "this installer is for ppc64le (IBM AC922); detected $(uname -m)"
[ "$(id -u)" = "0" ] || die "run as root: sudo $0"
command -v apt-get >/dev/null 2>&1 || die "apt-get is required (Ubuntu 22.04 ppc64el is the supported base)"

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
cd "$ROOT"

DRIVER_VERSION=${NV_RS_DRIVER_VERSION:-550.54.15}
AUTOLOAD=${AUTOLOAD:-1}
CACHE=${NV_RS_CACHE:-$HOME/.cache/nvdriver}

# --- 1. kernel: 4 KiB pages and headers -------------------------------------
PAGE_SIZE=$(getconf PAGESIZE 2>/dev/null || echo 65536)
if [ "$PAGE_SIZE" != "4096" ]; then
  die "kernel page size is $PAGE_SIZE, but nvidia_rs currently requires 4 KiB pages (CONFIG_PPC_4K_PAGES=y).
       Build and boot the 4 KiB kernel first: sudo ./tools/ac922/build-4k-kernel.sh
       (the stock Ubuntu 22.04 ppc64el kernel uses 64 KiB pages)."
fi
KREL=$(uname -r)
KDIR=/lib/modules/$KREL/build
if [ ! -e "$KDIR" ]; then
  [ "${NV_RS_SKIP_DEPS:-0}" = "1" ] || {
    say "installing kernel headers for $KREL"
    apt-get update -qq
    DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends "linux-headers-$KREL"
  }
  [ -e "$KDIR" ] || die "kernel headers not found at $KDIR for the running 4 KiB kernel"
fi

# --- 2. build dependencies and Rust -----------------------------------------
if [ "${NV_RS_SKIP_DEPS:-0}" != "1" ]; then
  say "installing build dependencies"
  apt-get update -qq
  DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
    build-essential python3 kmod curl ca-certificates xz-utils
fi
if ! command -v rustup >/dev/null 2>&1; then
  [ -x "$HOME/.cargo/bin/rustup" ] || {
    say "installing rustup"
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
      | sh -s -- -y --profile minimal --no-modify-path
  }
fi
export PATH="$HOME/.cargo/bin:$PATH"
command -v rustup >/dev/null 2>&1 || die "rustup installation failed"
# Entering the repository installs the pinned channel from rust-toolchain.toml.
say "preparing Rust toolchain (pinned in rust-toolchain.toml)"
rustup show active-toolchain >/dev/null
rustup component add rust-src >/dev/null

# --- 3. pre-GSP firmware (gv100.fw) -----------------------------------------
FW_REL=target/firmware/nvidia-rs/580.178.04/gv100.fw
if [ ! -f "$FW_REL" ] && [ -n "${NV_RS_GV100_FW:-}" ] && [ -f "$NV_RS_GV100_FW" ]; then
  say "staging gv100.fw from $NV_RS_GV100_FW"
  mkdir -p "$(dirname "$FW_REL")"
  cp "$NV_RS_GV100_FW" "$FW_REL"
fi
if [ ! -f "$FW_REL" ]; then
  RUN_FILE="$CACHE/NVIDIA-Linux-x86_64-580.178.04.run"
  if [ ! -f "$RUN_FILE" ]; then
    say "downloading NVIDIA-Linux-x86_64-580.178.04.run (379 MB, cached in $CACHE)"
    mkdir -p "$CACHE"
    curl -fL --proto '=https' --retry 3 -o "$RUN_FILE.tmp" \
      "https://us.download.nvidia.com/XFree86/Linux-x86_64/580.178.04/NVIDIA-Linux-x86_64-580.178.04.run"
    mv -f "$RUN_FILE.tmp" "$RUN_FILE"
  fi
  TMP=$(mktemp -d)
  trap 'rm -rf "$TMP"' EXIT
  say "extracting gv100 firmware from the 580.178.04 runfile"
  # -x only unpacks the makeself archive; the x86_64 platform check is skipped for extraction.
  sh "$RUN_FILE" -x --target "$TMP/extracted" >/dev/null
  mkdir -p "$(dirname "$FW_REL")"
  python3 tools/extract_gv100_firmware.py --family gv100 \
    --rm-object "$TMP/extracted/kernel/nvidia/nv-kernel.o_binary" \
    --out "$FW_REL"
  rm -rf "$TMP"
  trap - EXIT
fi
[ -f "$FW_REL" ] || die "gv100.fw was not staged"

# --- 4. install modules (built-in UVM, autoload, 550.x userspace ABI) -------
say "installing nvdriver (driver_version=$DRIVER_VERSION, BUILD_BRIDGES=0, AUTOLOAD=$AUTOLOAD)"
BUILD_BRIDGES=${BUILD_BRIDGES:-0} \
AUTOLOAD="$AUTOLOAD" \
MODPROBE_ARGS=${MODPROBE_ARGS:-"driver_version=$DRIVER_VERSION runtime_engines=1 pci_target=*"} \
  ./install.sh

# --- 5. initramfs and summary ------------------------------------------------
if [ "$AUTOLOAD" = "1" ] && command -v update-initramfs >/dev/null 2>&1; then
  say "refreshing initramfs for $KREL"
  update-initramfs -u -k "$KREL"
fi
say "done: nvidia_rs installed for $KREL"
echo "    modules: $(ls /lib/modules/$KREL/updates/nvdriver/nvidia_rs*.ko 2>/dev/null | tr '\n' ' ')"
echo "    reboot when ready, then check: nvidia-smi && cat /proc/modules | grep nvidia_rs"
echo "    rollback: sudo $ROOT/uninstall.sh"
