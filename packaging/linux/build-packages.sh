#!/usr/bin/env bash
# Builds the Linux packages from an already built release binary:
#   lv-studio-linux-x86_64.deb, lv-studio-linux-x86_64.rpm, LV-Studio-x86_64.AppImage
#
#   usage: build-packages.sh VERSION PATH/TO/lv-studio OUT_DIR [deb] [rpm] [appimage]
#
# Needs dpkg-deb (deb), rpmbuild (rpm) and curl (AppImage: downloads appimagetool). Set GLIBC_MIN to the
# maximum glibc requirement to allow (default 2.35, Ubuntu 22.04). AppImage needs readelf.
# Set APPIMAGE_UPDATE_INFO to embed an update channel and generate a .zsync file (needs zsyncmake).
set -euo pipefail

VERSION=$1; BIN=$2; OUT=$3; shift 3
KINDS=("$@"); [ ${#KINDS[@]} -eq 0 ] && KINDS=(deb rpm appimage)
GLIBC_MIN=${GLIBC_MIN:-2.35}
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
mkdir -p "$OUT"; OUT=$(cd "$OUT" && pwd)
WORK=$(mktemp -d); trap 'rm -rf "$WORK"' EXIT

# the file tree every package installs under /
stage() {
  local d=$1
  install -Dm755 "$BIN" "$d/usr/bin/lv-studio"
  install -Dm644 "$ROOT/packaging/lv-studio.desktop" "$d/usr/share/applications/lv-studio.desktop"
  for s in 16 32 48 64 128 256 512; do
    install -Dm644 "$ROOT/packaging/icons/lv-studio-$s.png" "$d/usr/share/icons/hicolor/${s}x${s}/apps/lv-studio.png"
  done
  install -Dm644 "$ROOT/packaging/linux/lv-studio-mime.xml" "$d/usr/share/mime/packages/lv-studio.xml"
  install -Dm644 "$ROOT/LICENSE" "$d/usr/share/doc/lv-studio/LICENSE"
  mkdir -p "$d/usr/share/lv-studio/examples"
  install -m644 "$ROOT"/examples/*.lvstudio "$d/usr/share/lv-studio/examples/"
}

for kind in "${KINDS[@]}"; do
  case $kind in
  deb)
    D=$WORK/deb; stage "$D"; mkdir -p "$D/DEBIAN"
    SIZE=$(du -sk "$D/usr" | cut -f1)
    cat > "$D/DEBIAN/control" <<CONTROL
Package: lv-studio
Version: $VERSION
Section: devel
Priority: optional
Architecture: amd64
Installed-Size: $SIZE
Depends: libc6 (>= $GLIBC_MIN), libgcc-s1, libxkbcommon0, libgl1, libx11-6, libxcursor1, libxi6, libxrandr2, libwayland-client0
Maintainer: LV Studio contributors <georgewoodall82@users.noreply.github.com>
Homepage: https://georgewoodall82.github.io/lv-studio/
Description: Visual UI designer for LVGL 9
 The canvas is rendered by the real LVGL library, and projects export clean C
 code for LVGL 9.0 to 9.6. Includes an MCP server for AI agents.
CONTROL
    dpkg-deb --root-owner-group -Zxz --build "$D" "$OUT/lv-studio-linux-x86_64.deb" >/dev/null
    echo "built $OUT/lv-studio-linux-x86_64.deb" ;;
  rpm)
    D=$WORK/rpmstage; stage "$D"
    rpmbuild -bb --quiet --target x86_64 \
      --define "_topdir $WORK/rpmtop" --define "lvs_version $VERSION" --define "glibc_min $GLIBC_MIN" \
      --define "lvs_stage $D" "$ROOT/packaging/linux/lv-studio.spec"
    cp "$WORK"/rpmtop/RPMS/x86_64/lv-studio-*.rpm "$OUT/lv-studio-linux-x86_64.rpm"
    echo "built $OUT/lv-studio-linux-x86_64.rpm" ;;
  appimage)
    A=$WORK/LV-Studio.AppDir; stage "$A"
    cp "$ROOT/packaging/icons/lv-studio-256.png" "$A/lv-studio.png"; cp "$A/lv-studio.png" "$A/.DirIcon"
    cp "$ROOT/packaging/lv-studio.desktop" "$A/lv-studio.desktop"
    # winit loads the XKB libraries at runtime, so ldd on lv-studio won't list them.
    # Keep glibc, libxcb itself and the graphics stack on the host.
    mkdir -p "$A/usr/lib"
    for lib in libxkbcommon.so.0 libxkbcommon-x11.so.0 libxcb-xkb.so.1; do
      src=$(ldconfig -p | awk -v lib="$lib" '$1 == lib && /x86-64/ && !found {print $NF; found=1}')
      if [ -z "$src" ] || [ ! -r "$src" ]; then
        echo "Missing $lib (on Debian/Ubuntu install libxkbcommon-x11-0 and libxcb-xkb1)" >&2
        exit 1
      fi
      install -m644 "$src" "$A/usr/lib/$lib"
    done
    ln -s libxkbcommon.so.0 "$A/usr/lib/libxkbcommon.so"
    ln -s libxkbcommon-x11.so.0 "$A/usr/lib/libxkbcommon-x11.so"
    for package in libxkbcommon0 libxkbcommon-x11-0 libxcb-xkb1; do
      notice="/usr/share/doc/$package/copyright"
      if [ -r "$notice" ]; then
        install -Dm644 "$notice" "$A/usr/share/doc/$package/copyright"
      fi
    done
    # RPM-based build hosts normally keep the same notices here instead.
    for package in libxkbcommon libxkbcommon-x11 libxcb; do
      if [ -d "/usr/share/licenses/$package" ]; then
        mkdir -p "$A/usr/share/licenses"
        cp -R "/usr/share/licenses/$package" "$A/usr/share/licenses/"
      fi
    done
    # Check the executable and the bundled libraries, not just the build host's glibc.
    NEEDED_GLIBC=$(LC_ALL=C readelf --version-info --wide "$A/usr/bin/lv-studio" "$A"/usr/lib/*.so.* |
      grep -oE 'GLIBC_[0-9]+(\.[0-9]+)+' | sed 's/^GLIBC_//' | sort -V | tail -n 1)
    if [ "$(printf '%s\n' "$NEEDED_GLIBC" "$GLIBC_MIN" | sort -V | tail -n 1)" != "$GLIBC_MIN" ]; then
      echo "AppImage needs glibc $NEEDED_GLIBC; expected at most $GLIBC_MIN" >&2
      exit 1
    fi
    echo "AppImage requires glibc $NEEDED_GLIBC or newer"
    cat > "$A/AppRun" <<'APPRUN'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
export LD_LIBRARY_PATH="$HERE/usr/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
exec "$HERE/usr/bin/lv-studio" "$@"
APPRUN
    chmod +x "$A/AppRun"
    TOOL=$WORK/appimagetool
    curl -fsSL -o "$TOOL" https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage
    chmod +x "$TOOL"
    UPDATE_ARGS=()
    if [ -n "${APPIMAGE_UPDATE_INFO:-}" ]; then
      command -v zsyncmake >/dev/null || { echo 'Install zsync to generate the update sidecar' >&2; exit 1; }
      UPDATE_ARGS=(-u "$APPIMAGE_UPDATE_INFO")
    fi
    IMAGE="$OUT/LV-Studio-x86_64.AppImage"
    # appimagetool calls zsyncmake without -o, so the sidecar is written in its working directory.
    (
      cd "$OUT"
      ARCH=x86_64 "$TOOL" --appimage-extract-and-run --no-appstream "${UPDATE_ARGS[@]}" "$A" "${IMAGE##*/}" >/dev/null
    )
    if [ "${#UPDATE_ARGS[@]}" -ne 0 ]; then
      test -s "$IMAGE.zsync" || { echo "Missing AppImage update file: $IMAGE.zsync" >&2; exit 1; }
    fi
    echo "built $OUT/LV-Studio-x86_64.AppImage" ;;
  *) echo "unknown package kind: $kind" >&2; exit 1 ;;
  esac
done
