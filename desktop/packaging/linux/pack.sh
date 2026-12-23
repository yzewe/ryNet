#!/usr/bin/env bash
set -euo pipefail
umask 022
here=$(cd "$(dirname "$0")" && pwd)
bin=$(readlink -f "$1")
ver=$2
out=$(mkdir -p "$3" && readlink -f "$3")
icons=$(readlink -f "$here/../../assets/icons")
libs=${RYNET_LIBS:-/opt/rynet-env/jammy/usr/lib/x86_64-linux-gnu}
[ -d "$libs" ] || libs=/usr/lib/x86_64-linux-gnu
[ -d "$libs" ] || libs=/usr/lib
tools=${XDG_CACHE_HOME:-$HOME/.cache}/rynet-build/tools
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$tools"

fetch() {
    local name=$1 url=$2 sum=$3 inner=${4:-}
    [ -x "$tools/$name" ] && return
    local tmp="$work/dl"
    curl -sSfL -o "$tmp" "$url"
    echo "$sum  $tmp" | sha256sum -c --quiet - || { echo "$name: bad checksum ($url)" >&2; exit 1; }
    if [ -n "$inner" ]; then tar -xzf "$tmp" -C "$tools" "$inner"; else install -m 755 "$tmp" "$tools/$name"; fi
}
fetch nfpm https://github.com/goreleaser/nfpm/releases/download/v2.47.0/nfpm_2.47.0_Linux_x86_64.tar.gz \
    0660ca602b2d2d2ae4781a06c692b3eeb9d437ffea05b831d76e41f4a3188783 nfpm
fetch appimagetool https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage \
    a6d71e2b6cd66f8e8d16c37ad164658985e0cf5fcaa950c90a482890cb9d13e0

app=$work/rynet
mkdir -p "$app/bin"
for f in rynet rynet-core rynet-cli; do install -m 755 "$bin/$f" "$app/bin/$f"; done

{
    cat <<END
name: rynet
arch: amd64
platform: linux
version: $ver
release: 1
section: net
priority: optional
maintainer: yzewe <noreply@github.com>
vendor: yzewe
homepage: https://github.com/yzewe/ryNet
license: GPL-3.0-or-later
description: |
  VPN client: VLESS (REALITY, Vision, XHTTP), Trojan, Hysteria 2;
  full-tunnel (TUN) mode, routes, subscriptions.
overrides:
  deb:
    depends: [libcap2-bin, libfontconfig1, libxkbcommon0, libxkbcommon-x11-0, libx11-6, libx11-xcb1, libxcb1, libxcursor1, libxi6, libwayland-client0]
  rpm:
    depends: [libcap, "libfontconfig.so.1()(64bit)", "libxkbcommon.so.0()(64bit)", "libxkbcommon-x11.so.0()(64bit)", "libX11.so.6()(64bit)", "libX11-xcb.so.1()(64bit)", "libxcb.so.1()(64bit)", "libXcursor.so.1()(64bit)", "libXi.so.6()(64bit)", "libwayland-client.so.0()(64bit)"]
  archlinux:
    depends: [libcap, fontconfig, libxkbcommon, libxkbcommon-x11, libx11, libxcb, libxcursor, libxi, wayland]
archlinux:
  scripts:
    postupgrade: $here/postinstall.sh
contents:
  - src: $app/
    dst: /opt/rynet
    type: tree
  - src: /opt/rynet/bin/rynet
    dst: /usr/bin/rynet
    type: symlink
  - src: /opt/rynet/bin/rynet-cli
    dst: /usr/bin/rynet-cli
    type: symlink
END
    while read -r src dst; do
        printf '  - src: %s\n    dst: %s\n    file_info:\n      mode: 0644\n' "$src" "$dst"
    done <<END
$here/rynet.desktop /usr/share/applications/rynet.desktop
$here/rynet-plugin.xml /usr/share/mime/packages/rynet-plugin.xml
$here/polkit/49-rynet-resolved.rules /opt/rynet/share/polkit/49-rynet-resolved.rules
$here/polkit/49-rynet-resolved.pkla /opt/rynet/share/polkit/49-rynet-resolved.pkla
$(for s in 16 24 32 48 64 128 256; do echo "$icons/app-$s.png /usr/share/icons/hicolor/${s}x${s}/apps/rynet.png"; done)
END
    cat <<END
scripts:
  postinstall: $here/postinstall.sh
  postremove: $here/postremove.sh
END
} > "$work/nfpm.yaml"
for p in deb rpm archlinux; do
    "$tools/nfpm" package -f "$work/nfpm.yaml" -p "$p" -t "$out/" >/dev/null
done

ad=$work/ryNet.AppDir
mkdir -p "$ad/usr/lib" "$ad/usr/share/icons/hicolor/256x256/apps"
cp -a "$app" "$ad/usr/lib/rynet"
mkdir "$ad/usr/lib/rynet/lib"
for l in libxkbcommon.so.0 libxkbcommon-x11.so.0; do
    cp -L "$libs/$l" "$ad/usr/lib/rynet/lib/$l"
    patchelf --set-rpath '$ORIGIN' "$ad/usr/lib/rynet/lib/$l"
done
patchelf --set-rpath '$ORIGIN/../lib' "$ad/usr/lib/rynet/bin/rynet"
install -m 755 "$here/AppRun" "$ad/AppRun"
sed 's/^Exec=rynet %U/Exec=rynet/' "$here/rynet.desktop" > "$ad/rynet.desktop"
cp "$icons/app-256.png" "$ad/rynet.png"
cp "$icons/app-256.png" "$ad/usr/share/icons/hicolor/256x256/apps/rynet.png"
ARCH=x86_64 "$tools/appimagetool" --appimage-extract-and-run -n "$ad" "$out/ryNet-$ver-x86_64.AppImage" >/dev/null 2>&1

tgz=$work/ryNet-linux-$ver
mkdir -p "$tgz"
cp -a "$app" "$tgz/rynet"
install -m 755 "$here/install.sh" "$tgz/install.sh"
cp "$here/rynet-plugin.xml" "$tgz/rynet-plugin.xml"
cp "$icons/app-256.png" "$tgz/rynet.png"
tar -C "$work" --owner=0 --group=0 -cf - "ryNet-linux-$ver" | gzip -9n > "$out/ryNet-linux-$ver.tar.gz"

cli=$work/ryNet-cli-linux-$ver
mkdir -p "$cli"
install -m 755 "$app/bin/rynet-cli" "$cli/rynet-cli"
tar -C "$work" --owner=0 --group=0 -cf - "ryNet-cli-linux-$ver" | gzip -9n > "$out/ryNet-cli-linux-$ver.tar.gz"
