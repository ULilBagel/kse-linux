#!/usr/bin/env bash
# Build a type 2 AppImage with a pinned Debian 12 GTK stack.
set -euo pipefail
cd "$(dirname "$0")/.."
[[ $(uname -m) == x86_64 ]] || { echo "Requires an x86-64 Linux builder" >&2; exit 1; }
cargo build --release --locked
bin=${CARGO_TARGET_DIR:-target}/release/kse-linux
python3 packaging/fetch.py
id=io.github.kse_linux.Editor.Experimental
work=$(mktemp -d "$PWD/target/appimage/build.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
app=$work/AppDir
sys=$work/sysroot
lib=$app/usr/lib
share=$app/usr/share
cache=$PWD/target/appimage/cache
mkdir -p "$lib"/{gio/modules,loaders} "$share"/{applications,icons/hicolor/scalable/apps,doc} "$sys"
while read -r checksum path; do
    dpkg-deb -x "$cache/${path##*/}" "$sys"
done < packaging/debian.lock

install -Dm755 "$bin" "$app/usr/bin/kse-linux-experimental"
install -m755 packaging/AppRun "$app/"
install -m644 "packaging/$id.desktop" "$app/"
install -m644 "packaging/$id.svg" "$app/"
ln -s "$id.svg" "$app/.DirIcon"
cp "$app/$id.desktop" "$share/applications/"
cp -a "$sys/usr/share/icons/hicolor/." "$share/icons/hicolor/"
cp "$app/$id.svg" "$share/icons/hicolor/scalable/apps/"
mkdir -p "$share/icons/Adwaita"
cp -a "$sys/usr/share/icons/Adwaita/"{index.theme,scalable} "$share/icons/Adwaita/"
cp -a "$sys/usr/share/glib-2.0" "$share/"
glib-compile-schemas "$share/glib-2.0/schemas"
cp packaging/debian.lock "$share/doc/"
install -Dm644 CREDITS.md "$share/doc/kse-linux/CREDITS.md"
install -Dm644 LICENSE "$share/doc/kse-linux/LICENSE"
for copyright in "$sys"/usr/share/doc/*/copyright; do
    pkg=$(basename "$(dirname "$copyright")")
    install -Dm644 "$copyright" "$share/doc/$pkg/copyright"
done

arch=x86_64-linux-gnu
pixbuf=$sys/usr/lib/$arch/gdk-pixbuf-2.0
cp "$pixbuf/gdk-pixbuf-query-loaders" "$lib/"
cp "$pixbuf/2.10.0/loaders/libpixbufloader-svg.so" "$lib/loaders/"
ibus=gtk-4.0/4.0.0/immodules/libim-ibus.so
install -Dm644 "$sys/usr/lib/$arch/$ibus" "$lib/$ibus"
# Only include the dependency closure of the editor, loaders and input method.
export LC_ALL=C
for file in "$app/usr/bin/kse-linux-experimental" "$lib/$ibus" "$lib"/loaders/*.so "$lib/gdk-pixbuf-query-loaders"; do
    LD_LIBRARY_PATH="$sys/usr/lib/$arch:$sys/lib/$arch" ldd "$file" > "$work/linked"
    while read -r soname arrow path rest; do
        [[ $arrow == '=>' ]] || continue
        case "$soname" in
            libc.so.*|libm.so.*|libdl.so.*|libresolv.so.*|libpthread.so.*|librt.so.*|libgcc_s.so.*|libstdc++.so.*) continue ;;
        esac
        [[ $path == "$sys/"* ]] || { echo "Unbundled dependency $soname at $path" >&2; exit 1; }
        cp -L "$path" "$lib/$soname"
    done < "$work/linked"
done
LD_LIBRARY_PATH="$lib" ldd -r "$app/usr/bin/kse-linux-experimental" > "$work/report"
if grep -E 'not found|undefined symbol' "$work/report"; then exit 1; fi
"$app/AppRun" --version
mkdir -p artifacts
output=KSE-Linux-Experimental-x86_64.AppImage
mksquashfs "$app" "$work/data.squashfs" -noappend -no-xattrs -all-root \
    -comp zstd -Xcompression-level 19 -b 1M -processors 4 -no-progress -mkfs-time 0 -all-time 0
python3 packaging/embed-update.py "$cache/runtime-x86_64" "$work/runtime"
cat "$work/runtime" "$work/data.squashfs" > "$work/$output"
chmod +x "$work/$output"
"$work/$output" --appimage-extract-and-run --version
[[ $("$work/$output" --appimage-updateinfo) == "$(cat packaging/update-info)" ]]
version=$("$bin" --version | cut -d " " -f2)
dpkg-deb -x "$cache/zsync.deb" "$work/tools"
(
    cd "$work"
    sha256sum "$output" > "$output.sha256"
    tools/usr/bin/zsyncmake -u "https://github.com/ULilBagel/kse-linux/releases/download/v$version/$output" \
        -o "$output.zsync" "$output"
)
mv "$work/$output" "$work/$output.sha256" "$work/$output.zsync" artifacts/
