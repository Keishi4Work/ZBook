#!/usr/bin/env bash
# Đóng gói binary đã build thành .rpm và AppImage.
#
#   package.sh zbook  target/release/zbook     ->  .rpm và AppImage, kèm PDFium, llama.cpp và phần giọng đọc
#   package.sh spikes target/release/spikes    ->  chỉ AppImage
#
# Biến:      VERSION (0.1.0), RELEASE (1), OUT (dist/).
# Cần:       rpmbuild, patchelf, rsvg-convert, curl, file; gói zbook cần thêm git, cmake, g++, python3, libvulkan-dev.
set -euo pipefail

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
for need in rpmbuild patchelf rsvg-convert curl file; do
    command -v $need >/dev/null || { echo "Thiếu lệnh: $need" >&2; exit 1; }
done
[[ $# -eq 2 ]] || { sed -n '2,8p' "$0" | cut -c3-; exit 2; }
app=$1 binary=$(realpath "$2")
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
# Binary nằm chung chỗ với file đi kèm, vì app tìm runtime/ cạnh chính nó. Trong bin/ chỉ là
# symlink: current_exe() của tiến trình trả về đường dẫn thật.
install -Dm755 "$binary" "$root/lib/$app/$app"
strip --strip-debug "$root/lib/$app/$app"
mkdir -p "$root/bin"
ln -s "../lib/$app/$app" "$root/bin/$app"
install -Dm644 "$here/$appid.desktop" "$root/share/applications/$appid.desktop"
svg=$here/icons/io.github.keishi4work.Zbook.svg
install -Dm644 "$svg" "$root/share/icons/hicolor/scalable/apps/$appid.svg"
for s in 48 128 256; do
    mkdir -p "$root/share/icons/hicolor/${s}x$s/apps"
    rsvg-convert -w $s -h $s "$svg" -o "$root/share/icons/hicolor/${s}x$s/apps/$appid.png"
done
if [[ $app == zbook ]]; then
    # Cùng bản và SHA-256 với bảng ở docs/09-build-plan.md, mục M0.
    pdfium=$(fetch pdfium-8230.tgz https://github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F8230/pdfium-linux-x64.tgz \
        c6574db9540041abed514ec5ab51a764a281b9c36bee764b81397ac39ead63a8)
    mkdir -p "$work/pdfium" "$root/lib/zbook/runtime/pdfium"
    tar xzf "$pdfium" -C "$work/pdfium"
    install -m755 "$work/pdfium/lib/libpdfium.so" "$root/lib/zbook/runtime/pdfium/"
    cp -r "$work/pdfium/LICENSE" "$root/lib/zbook/runtime/pdfium/"
    if [[ -d $work/pdfium/licenses ]]; then cp -r "$work/pdfium/licenses" "$root/lib/zbook/runtime/pdfium/"; fi

    # Bản Vulkan: chạy được trên GPU của mọi hãng, máy không có GPU dùng được thì tự chuyển sang CPU.
    llama=$(fetch llama-b12939.tgz https://github.com/ggml-org/llama.cpp/releases/download/b12939/llama-b12939-bin-ubuntu-vulkan-x64.tar.gz \
        059d59e6debfc0888d2784d99413688fc5d7f2cbf1f51077b2523f9264d8a447)
    mkdir -p "$work/llama" "$root/lib/zbook/runtime/llama"
    tar xzf "$llama" -C "$work/llama" --strip-components=1
    # Chỉ lấy máy chủ và thư viện nó nạp. libggml-*.so là các bản cho từng đời CPU và cho Vulkan,
    # ggml tự chọn lúc chạy; bản RPC nói chuyện qua mạng nên bỏ.
    rm "$work"/llama/libggml-rpc.so
    cp -a "$work"/llama/{LICENSE,llama-server,libllama-server-impl.so} \
        "$work"/llama/lib{ggml,llama,llama-common,mtmd}.so.* "$work"/llama/libggml-*.so* \
        "$root/lib/zbook/runtime/llama/"

    # Đọc thành tiếng: thư viện chạy giọng, và ONNX Runtime cho model bố cục trang. Model do người dùng bấm tải.
    "$here/audiocpp.sh" "$root/lib/zbook/runtime/audiocpp"
    # Bộ nén AAC nằm thẳng trong binary nên giấy phép phải đi kèm.
    install -Dm644 "$here/../licenses/fdk-aac.txt" "$root/lib/zbook/licenses/fdk-aac.txt"
    onnx=$(fetch onnxruntime-1.32.0.tgz https://github.com/microsoft/onnxruntime/releases/download/v1.32.0/onnxruntime-linux-x64-1.32.0.tgz \
        bb169b7e374731730d2ae406fb39de7be4b315f413a9132efe896261c31bb503)
    mkdir -p "$work/onnx" "$root/lib/zbook/runtime/onnxruntime"
    tar xzf "$onnx" -C "$work/onnx" --strip-components=1
    cp -L "$work/onnx/lib/libonnxruntime.so" "$work"/onnx/{LICENSE,ThirdPartyNotices.txt} \
        "$root/lib/zbook/runtime/onnxruntime/"
fi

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
    patchelf --force-rpath --set-rpath '$ORIGIN/../bundled' "$appdir/usr/lib/$app/$app"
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
