#!/usr/bin/env bash
set -euo pipefail
here=$(cd "$(dirname "$0")/../.." && pwd)
repo=$(cd "$here/.." && pwd)
mkdir -p "$1"
out=$(cd "$1" && pwd)
archs=${*:2}
archs=${archs:-aarch64 x86_64}
ver=$(sed -n 's/^version = "\(.*\)"/\1/p' "$here/Cargo.toml" | head -1)
export MACOSX_DEPLOYMENT_TARGET=11.0
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
app="$work/dmg/ryNet.app"
bins="rynet rynet-core rynet-cli rynet-helper"
[ -n "${RYNET_CORE_ONLY:-}" ] && bins="rynet-core rynet-cli rynet-helper"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"

if [ -z "${RYNET_CORE_ONLY:-}" ]; then
    mkdir -p "$app/Contents/Frameworks"
    set --
    for a in $archs; do
        swiftc -O -wmo -swift-version 5 -module-name ryNetMac -emit-library -target "$(echo "$a" | sed s/aarch64/arm64/)-apple-macos14.0" \
            -Xlinker -install_name -Xlinker @executable_path/../Frameworks/libryNetMac.dylib -o "$work/mac-$a.dylib" "$here"/mac/*.swift
        set -- "$@" "$work/mac-$a.dylib"
    done
    lipo -create "$@" -output "$app/Contents/Frameworks/libryNetMac.dylib"
    strip -x "$app/Contents/Frameworks/libryNetMac.dylib"
    codesign --force -s - "$app/Contents/Frameworks/libryNetMac.dylib"
    [ -z "${RYNET_WINDOW_ONLY:-}" ] || exit 0
fi

for a in $archs; do
    t=$a-apple-darwin
    rustup target add "$t" >/dev/null 2>&1
    (cd "$repo/core" && RYNET_VERSION=$ver cargo build --release --locked -p rv-desktop -p rv-mac --features rv-desktop/plugins --target "$t")
    [ -n "${RYNET_CORE_ONLY:-}" ] || (cd "$here" && cargo build --release --locked --target "$t")
    mkdir -p "$work/$a"
    for b in $bins; do cp "$([ "$b" = rynet ] && echo "$here" || echo "$repo/core")/target/$t/release/$b" "$work/$a/"; done
done
for b in $bins; do
    set --
    for a in $archs; do set -- "$@" "$work/$a/$b"; done
    lipo -create "$@" -output "$app/Contents/MacOS/$b"
done
if [ -n "${RYNET_CORE_ONLY:-}" ]; then
    rm -rf "$out/ryNet.app"
    mv "$app" "$out/"
    exit
fi
sed "s/@VERSION@/$ver/;s/@MINIMUM@/$MACOSX_DEPLOYMENT_TARGET/" "$here/packaging/macos/Info.plist" > "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"
cp "$here/packaging/macos/rynet.icns" "$app/Contents/Resources/"
mkdir -p "$app/Contents/Resources/en.lproj" "$app/Contents/Resources/ru.lproj"
for b in rynet-core rynet-cli rynet-helper; do codesign --force -s - -i "dev.yzewe.rynet.${b#rynet-}" "$app/Contents/MacOS/$b"; done
codesign --force -s - "$app"
codesign --verify --deep --strict "$app"
case $archs in
    *' '*) kind=universal ;;
    aarch64) kind=arm64 ;;
    *) kind=$archs ;;
esac
ln -s /Applications "$work/dmg/Applications"
mkdir "$work/dmg/.background" "$work/at"
cp "$here/packaging/macos/background.tiff" "$work/dmg/.background/"
cp "$here/packaging/macos/rynet.icns" "$work/dmg/.VolumeIcon.icns"
hdiutil create -quiet -volname ryNet -srcfolder "$work/dmg" -fs HFS+ -format UDRW "$work/ryNet.dmg"
hdiutil attach -quiet -nobrowse -noautoopen -mountpoint "$work/at/ryNet" "$work/ryNet.dmg"
python3 "$here/packaging/macos/window.py" "$work/at/ryNet"
xattr -wx com.apple.FinderInfo "$(printf '%016d0400%044d' 0 0)" "$work/at/ryNet"
hdiutil detach -quiet "$work/at/ryNet"
hdiutil convert -quiet "$work/ryNet.dmg" -format ULFO -ov -o "$out/ryNet-$ver-macos-$kind.dmg"
du -sh "$app"
ls -l "$app/Contents/MacOS" "$out"
