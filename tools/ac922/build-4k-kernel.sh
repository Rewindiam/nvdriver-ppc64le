#!/usr/bin/env bash
# Build and install a 4 KiB-page Ubuntu 22.04 kernel for IBM AC922 (POWER9 ppc64le).
# nvdriver is 4K-only today; the stock Ubuntu ppc64el kernel uses 64K pages.
#
# Run on the AC922 (native ppc64le, Ubuntu 22.04), as root:
#   sudo ./build-4k-kernel.sh
#
# Environment:
#   SRC_DIR   source tree (default: /usr/src/linux-5.15.0-208.218)
#   LOCALVER  CONFIG_LOCALVERSION (default: -ac922-4k)
#   JOBS      make -j (default: nproc)
#   KEEP_DEBUG=1  keep DWARF/BTF debug info (default off: faster, less RAM)
set -euo pipefail

say() { printf '==> %s\n' "$*"; }
die() { printf 'ERROR: %s\n' "$*" >&2; exit 1; }

[ "$(uname -m)" = "ppc64le" ] || die "run on the ppc64le target (AC922)"
[ "$(id -u)" = "0" ] || die "run as root: sudo $0"
command -v apt-get >/dev/null 2>&1 || die "apt-get is required (Ubuntu 22.04 ppc64el)"

VER=5.15.0-208.218
SRC_DIR=${SRC_DIR:-/usr/src/linux-5.15.0-208.218}
LOCALVER=${LOCALVER:--ac922-4k}
JOBS=${JOBS:-$(nproc)}

say "installing build dependencies"
apt-get update -qq
DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
  build-essential bc bison flex libssl-dev libelf-dev dwarves rsync cpio \
  xz-utils lz4 zstd kmod python3 curl ca-certificates dpkg-dev patch

if [ ! -f "$SRC_DIR/Makefile" ]; then
  say "fetching Ubuntu $VER source (ports.ubuntu.com)"
  mkdir -p /usr/src/nvdriver-kernel-src
  cd /usr/src/nvdriver-kernel-src
  base=http://ports.ubuntu.com/ubuntu-ports/pool/main/l/linux
  for f in linux_${VER}.dsc linux_5.15.0.orig.tar.gz linux_${VER}.diff.gz; do
    [ -f "$f" ] || curl -fsSLO "$base/$f"
  done
  dpkg-source -x "linux_${VER}.dsc" "$SRC_DIR"
fi
# Format-1.0 Ubuntu source diffs can leave newly added helper scripts without
# their exec bit after dpkg-source; restore it before Kbuild runs them.
grep -rlI '^#!' "$SRC_DIR/scripts" "$SRC_DIR/tools" "$SRC_DIR/debian" "$SRC_DIR/debian.master" 2>/dev/null \
  | xargs -r chmod +x

cd "$SRC_DIR"
if [ -r /boot/config-$(uname -r) ]; then
  cp /boot/config-$(uname -r) .config
elif [ -f /usr/src/linux-headers-5.15.0-208-generic/.config ]; then
  cp /usr/src/linux-headers-5.15.0-208-generic/.config .config
else
  say "no stock config found; starting from ppc64le defconfig"
  make ARCH=powerpc ppc64le_defconfig
fi

say "switching to 4 KiB pages and localversion '$LOCALVER'"
scripts/config --file .config \
  --disable PPC_64K_PAGES --enable PPC_4K_PAGES \
  --set-str LOCALVERSION "$LOCALVER" --disable LOCALVERSION_AUTO \
  --disable SYSTEM_TRUSTED_KEYS --disable SYSTEM_REVOCATION_KEYS
if [ "${KEEP_DEBUG:-0}" != "1" ]; then
  scripts/config --file .config --disable DEBUG_INFO --disable DEBUG_INFO_BTF
fi
make ARCH=powerpc olddefconfig
grep -q '^CONFIG_PPC_4K_PAGES=y$' .config || die "CONFIG_PPC_4K_PAGES is not enabled after olddefconfig"
grep -qE '^# CONFIG_PPC_64K_PAGES is not set$|^# CONFIG_PPC_64K_PAGES ' .config || die "CONFIG_PPC_64K_PAGES is still enabled"
grep -q '^CONFIG_MODULES=y$' .config || die "CONFIG_MODULES is not enabled"
grep -q '^CONFIG_MODVERSIONS=y$' .config || die "CONFIG_MODVERSIONS is not enabled"

KREL=$(make -s ARCH=powerpc kernelrelease)
say "building $KREL with $JOBS jobs"
make ARCH=powerpc -j"$JOBS" vmlinux modules
say "installing modules for $KREL"
make ARCH=powerpc modules_install
install -d "/lib/modules/$KREL"
ln -sfn "$SRC_DIR" "/lib/modules/$KREL/build"
ln -sfn "$SRC_DIR" "/lib/modules/$KREL/source"
install -m 0644 vmlinux "/boot/vmlinux-$KREL"
install -m 0644 System.map "/boot/System.map-$KREL"
install -m 0644 .config "/boot/config-$KREL"
say "creating initramfs"
if command -v update-initramfs >/dev/null 2>&1; then
  update-initramfs -c -k "$KREL"
elif command -v mkinitramfs >/dev/null 2>&1; then
  mkinitramfs -o "/boot/initrd.img-$KREL" "$KREL"
fi
say "updating bootloader configuration"
if command -v update-grub >/dev/null 2>&1; then
  update-grub
elif command -v grub-mkconfig >/dev/null 2>&1; then
  grub-mkconfig -o /boot/grub/grub.cfg
else
  echo "WARN: no update-grub/grub-mkconfig found; add /boot/vmlinux-$KREL to the bootloader manually." >&2
fi
say "done: $KREL (PAGESIZE=$(getconf PAGESIZE)). Select it in GRUB/petitboot and reboot."
