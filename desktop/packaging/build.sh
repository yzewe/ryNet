#!/usr/bin/env bash
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
repo=$(cd "$here/.." && pwd)
out=$(mkdir -p "$1" && readlink -f "$1")
targets=${*:2}
targets=${targets:-linux windows}
ver=$(sed -n 's/^version = "\(.*\)"/\1/p' "$here/Cargo.toml" | head -1)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
for z in /opt/zig "$HOME"/.local/opt/zig-*; do [ -d "$z" ] && PATH="$z:$PATH"; done

for t in $targets; do
    case $t in
        linux) triple=x86_64-unknown-linux-gnu; abi=.2.28; exe= ;;
        windows) triple=x86_64-pc-windows-gnu; abi=; exe=.exe ;;
        *) echo "unknown target: $t" >&2; exit 1 ;;
    esac
    (cd "$repo/core" && RYNET_VERSION=$ver cargo zigbuild --release -q --locked -p rv-desktop --features plugins --target "$triple$abi")
    (cd "$here" && cargo zigbuild --release -q --locked --target "$triple$abi")
    app="$work/$t/ryNet"
    mkdir -p "$app"
    cp "$here/target/$triple/release/rynet$exe" "$app/"
    cp "$repo/core/target/$triple/release/rynet-core$exe" "$repo/core/target/$triple/release/rynet-cli$exe" "$app/"
    if [ "$t" = linux ]; then
        "$here/packaging/linux/pack.sh" "$app" "$ver" "$out"
    else
        cp "$here/packaging/windows/wintun.dll" "$here/packaging/windows/wintun-LICENSE.txt" "$app/"
        mkdir -p "$app/data"
        rm -f "$out/ryNet-$ver-portable.zip"
        (cd "$work/$t" && python3 -m zipfile -c "$out/ryNet-$ver-portable.zip" ryNet)
    fi
done
ls -l "$out"
