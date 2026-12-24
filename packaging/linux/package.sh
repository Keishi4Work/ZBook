#!/usr/bin/env bash
# Đóng gói binary đã build thành .rpm và AppImage.
#
#   package.sh zbook  target/release/zbook  [--runtime <thư mục>]   ->  .rpm và AppImage
#   package.sh spikes target/release/spikes                         ->  chỉ AppImage
#
# --runtime: nội dung chép vào lib/zbook (libpdfium.so, llama/...). App tìm nó ở
#            <thư mục chứa binary>/../lib/zbook, giống nhau trong cả hai loại gói.
# Biến:      VERSION (0.1.0), RELEASE (1), OUT (dist/).
# Cần:       rpmbuild, patchelf, rsvg-convert, curl, file.
set -euo pipefail

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
for need in rpmbuild patchelf rsvg-convert curl file; do
    command -v $need >/dev/null || { echo "Thiếu lệnh: $need" >&2; exit 1; }
done
[[ $# -ge 2 ]] || { sed -n '2,11p' "$0" | cut -c3-; exit 2; }
app=$1 binary=$(realpath "$2"); shift 2
runtime=
while [[ $# -gt 0 ]]; do
    case $1 in
        --runtime) runtime=$(realpath "$2"); shift 2 ;;
        *) echo "Không hiểu tham số: $1" >&2; exit 2 ;;
    esac
done
case $app in
    zbook) appid=io.github.keishi4work.Zbook ;;
    spikes) appid=io.github.keishi4work.ZbookSpikes ;;
    *) echo "App phải là zbook hoặc spikes" >&2; exit 2 ;;
esac

version=${VERSION:-0.1.0} release=${RELEASE:-1}
out=$(realpath -m "${OUT:-dist}")
cache=${XDG_CACHE_HOME:-$HOME/.cache}/zbook-packaging
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
mkdir -p "$out" "$cache"

fetch() { # tên url sha256
    local f=$cache/$1-${3:0:12}
    [[ -f $f ]] || curl -fsSL --retry 3 -o "$f" "$2" || { rm -f "$f"; return 1; }
    # Kiểm cả bản trong cache. Trong $(…) bash tắt "set -e", nên phải tự thoát.
    echo "$3  $f" | sha256sum -c --quiet >&2 || { rm -f "$f"; echo "Sai SHA-256: $2" >&2; return 1; }
    chmod +x "$f"
    echo "$f"
}

# Cây thư mục chung của hai loại gói.
root=$work/root/usr
install -Dm755 "$binary" "$root/bin/$app"
strip --strip-debug "$root/bin/$app"
install -Dm644 "$here/$appid.desktop" "$root/share/applications/$appid.desktop"
svg=$here/icons/io.github.keishi4work.Zbook.svg
install -Dm644 "$svg" "$root/share/icons/hicolor/scalable/apps/$appid.svg"
for s in 48 128 256; do
    mkdir -p "$root/share/icons/hicolor/${s}x$s/apps"
    rsvg-convert -w $s -h $s "$svg" -o "$root/share/icons/hicolor/${s}x$s/apps/$appid.png"
done
mkdir -p "$root/lib/zbook"
if [[ -n $runtime ]]; then cp -a "$runtime/." "$root/lib/zbook/"; fi

if [[ $app == zbook ]]; then
    rpmbuild -bb --quiet --target x86_64 \
        --define "_topdir $work/rpm" --define "_rpmdir $work/rpms" \
        --define "zroot $work/root" --define "zversion $version" --define "zrelease $release" \
        "$here/zbook.spec"
    cp "$work"/rpms/x86_64/*.rpm "$out/"
fi

# AppImage: thêm các thư viện nhỏ mà không phải bản phân phối nào cũng có sẵn.
# Không đóng gói libc, fontconfig, freetype, libxcb, wayland hay Vulkan: chúng phải
# khớp với driver và cấu hình của máy.
appdir=$work/AppDir
cp -a "$work/root" "$appdir"
ldd "$binary" | awk '$1 ~ /^lib(xkbcommon|xkbcommon-x11|xcb-xkb)\.so/ { print $3 }' |
    while read -r lib; do install -Dm755 "$lib" "$appdir/usr/lib/bundled/$(basename "$lib")"; done
if [[ -d $appdir/usr/lib/bundled ]]; then
    # shellcheck disable=SC2016
    patchelf --force-rpath --set-rpath '$ORIGIN/../lib/bundled' "$appdir/usr/bin/$app"
    # shellcheck disable=SC2016
    patchelf --force-rpath --set-rpath '$ORIGIN' "$appdir"/usr/lib/bundled/*
fi
sed -e "s/@APPID@/$appid/" -e "s/@BIN@/$app/" "$here/AppRun" > "$appdir/AppRun"
chmod 755 "$appdir/AppRun"
cp "$here/$appid.desktop" "$appdir/"
cp "$svg" "$appdir/$appid.svg"
ln -s "$appid.svg" "$appdir/.DirIcon"

tool=$(fetch appimagetool https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage \
    ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0)
# Runtime lấy từ chính appimagetool đã ghim: nguồn phát hành của runtime là bản
# "continuous", bị ghi đè nên không ghim SHA-256 được. Bản này không cần libfuse2.
head -c "$("$tool" --appimage-offset)" "$tool" > "$work/runtime"
name=$([[ $app == zbook ]] && echo Zbook || echo Zbook-spikes)
ARCH=x86_64 "$tool" --appimage-extract-and-run --no-appstream --runtime-file "$work/runtime" \
    "$appdir" "$out/$name-$version-$release-x86_64.AppImage" >"$work/tool.log" 2>&1 ||
    { cat "$work/tool.log" >&2; exit 1; }

(cd "$out" && ls -lh)
