#!/usr/bin/env bash
# Dựng bộ cài Windows ngay trên Linux: build bằng MinGW, thử bằng Wine, không cần máy Windows hay GitHub Actions.
#
#   package.sh                   ->  dist/Zbook-<VERSION>-<RELEASE>-windows-x64-setup.exe
#
# Biến:      VERSION (0.1.0), RELEASE (1), OUT (dist/), KEEP (giữ lại thư mục app đã xếp, để chạy thử).
# Cần:       rustup target x86_64-pc-windows-gnu; gói Ubuntu: gcc-mingw-w64-x86-64-posix g++-mingw-w64-x86-64-posix
#            nsis wine64 p7zip-full unzip zstd curl python3 cmake.
set -euo pipefail

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
repo=$(cd "$here/../.." && pwd)
for need in x86_64-w64-mingw32-g++-posix makensis wine 7z unzip zstd curl python3 cmake cargo; do
    command -v $need >/dev/null || { echo "Thiếu lệnh: $need" >&2; exit 1; }
done
# shellcheck source=../fetch.sh
. "$here/../fetch.sh"
version=${VERSION:-0.1.0} release=${RELEASE:-1}
out=$(realpath -m "${OUT:-$repo/dist}")
target=x86_64-pc-windows-gnu
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
app=$work/app
mkdir -p "$out" "$app/runtime"

"$here/shaders.sh" "$cache/shaders"
(
    cd "$repo"
    export GPUI_SHADERS_DIR=$cache/shaders CARGO_INCREMENTAL=0
    export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc-posix
    # Thư viện C++ của FDK AAC và luồng của MinGW nằm luôn trong file exe
    export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS="-C link-arg=-static"
    export CC_x86_64_pc_windows_gnu=$here/mingw-cc.sh CXX_x86_64_pc_windows_gnu=x86_64-w64-mingw32-g++-posix
    export AR_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc-ar-posix
    cargo build --release --locked -p zbook --target $target
)
install -m755 "${CARGO_TARGET_DIR:-$repo/target}/$target/release/zbook.exe" "$app/"

# Cùng bản và SHA-256 với bảng ở docs/09-build-plan.md, mục M0.
pdfium=$(fetch pdfium-win-8230.tgz https://github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F8230/pdfium-win-x64.tgz \
    87e9e231c61305fb571cd18e2fa19f9d95a2f3604bd2214a82153da9bfaebdfa)
mkdir -p "$work/pdfium" "$app/runtime/pdfium"
tar xzf "$pdfium" -C "$work/pdfium"
cp -r "$work"/pdfium/{bin/pdfium.dll,LICENSE,licenses} "$app/runtime/pdfium/"

llama=$(fetch llama-win-b12939.zip https://github.com/ggml-org/llama.cpp/releases/download/b12939/llama-b12939-bin-win-vulkan-x64.zip \
    c12b1deb323c3ec7158d6c16184fcd701b7da2ec5ad1c7d929c50931d3c14edf)
mkdir -p "$work/llama" "$app/runtime/llama"
unzip -q "$llama" -d "$work/llama"
# Chỉ lấy máy chủ và thư viện nó nạp; bản RPC nói chuyện qua mạng nên bỏ.
rm "$work"/llama/ggml-rpc.dll
cp "$work"/llama/{llama-server.exe,llama-server-impl.dll,llama-common.dll,llama.dll,mtmd.dll,libomp.dll} \
    "$work"/llama/ggml*.dll "$work"/llama/LICENSE* "$app/runtime/llama/"

"$here/../linux/audiocpp.sh" "$app/runtime/audiocpp" windows
install -Dm644 "$here/../licenses/fdk-aac.txt" "$app/licenses/fdk-aac.txt"
onnx=$(fetch onnxruntime-win-1.32.0.zip https://github.com/microsoft/onnxruntime/releases/download/v1.32.0/onnxruntime-win-x64-1.32.0.zip \
    aaa1d04fcf86bd31e84b90bc0cbde80e632bd0720dcc5d8ba05c4fe45c09d127)
mkdir -p "$app/runtime/onnxruntime"
unzip -q -j "$onnx" '*/lib/onnxruntime.dll' '*/LICENSE' '*/ThirdPartyNotices.txt' -d "$app/runtime/onnxruntime"

# Windows không có trình quản lý gói để kéo Tesseract về, nên kèm luôn, cùng tiếng Việt và tiếng Anh.
tesseract=$(fetch tesseract-win-5.5.6.exe https://github.com/tesseract-ocr/tesseract/releases/download/5.5.6/tesseract-ocr-w64-setup-5.5.6.20261219.exe \
    094084a2c183be3b2d834ae5e15a942ebb85695ea164b1364e50d650c931d7e8)
data=https://raw.githubusercontent.com/tesseract-ocr/tessdata_fast/4.1.0
vie=$(fetch vie.traineddata $data/vie.traineddata 79df64caf7bcfb2a27df5042ecb6121e196eada34da774956995747636d5bfa1)
eng=$(fetch eng.traineddata $data/eng.traineddata 7d4322bd2a7749724879683fc3912cb542f19906c83bcc1a52132556427170b2)
7z x -y -o"$work/tesseract" "$tesseract" >/dev/null
mkdir -p "$app/runtime/tesseract/tessdata"
python3 - "$work/tesseract" "$app/runtime/tesseract" <<'PY'
# Chép tesseract.exe và đúng các DLL nó cần; phần còn lại của bộ cài là công cụ huấn luyện
import os, re, shutil, subprocess, sys
source, to = sys.argv[1:]
have = {name.lower(): name for name in os.listdir(source)}
todo, done = ["tesseract.exe"], set()
while todo:
    name = todo.pop()
    if name in done:
        continue
    done.add(name)
    path = os.path.join(source, have[name])
    shutil.copy(path, to)
    dump = subprocess.run(["x86_64-w64-mingw32-objdump", "-p", path], capture_output=True, text=True, check=True).stdout
    todo += [n for n in map(str.lower, re.findall(r"DLL Name: (\S+)", dump)) if n in have]
PY
cp -r "$work/tesseract/tessdata/configs" "$app/runtime/tesseract/tessdata/"
cp "$work"/tesseract/doc/{LICENSE,AUTHORS} "$app/runtime/tesseract/"
install -m644 "$vie" "$app/runtime/tesseract/tessdata/vie.traineddata"
install -m644 "$eng" "$app/runtime/tesseract/tessdata/eng.traineddata"

# Thư viện C++ của Microsoft cho llama.cpp và ONNX Runtime: Windows mới cài chưa có, và cài bản chung thì cần quyền
# admin. Cạnh zbook.exe là cho ONNX Runtime, vì app tự nạp nó; llama-server tìm ngay cạnh mình.
vc=$(fetch vc14_runtime-14.52.conda https://conda.anaconda.org/conda-forge/win-64/vc14_runtime-14.52.37029-h0e191be_46.conda \
    8291fefd950b3cab8770327ce3db243bb9c6cbe9a4fb9e635dd260bb2bb514d7)
mkdir -p "$work/vc"
unzip -q "$vc" -d "$work/vc"
for part in "$work"/vc/*.tar.zst; do zstd -q -dc "$part" | tar x -C "$work/vc"; done
for dll in msvcp140 msvcp140_1 vcruntime140 vcruntime140_1; do
    install -m644 "$work/vc/$dll.dll" "$app/"
    install -m644 "$work/vc/$dll.dll" "$app/runtime/llama/"
done
install -m644 "$work/vc/info/licenses/LICENSE.TXT" "$app/licenses/microsoft-vc-runtime.txt"

# Danh sách file ở lớp ngoài, để bộ gỡ chỉ xóa đúng những gì đã cài
find "$app" -maxdepth 1 -type f -printf '    Delete "$INSTDIR\\%f"\n' > "$work/files.nsh"
name=Zbook-$version-$release-windows-x64-setup.exe
(cd "$here" && makensis -V2 -DAPP="$app" -DOUT="$out/$name" -DVERSION="$version" -DRELEASE="$release" \
    -DKIB="$(du -sk "$app" | cut -f1)" -DFILES="$work/files.nsh" zbook.nsi)
if [[ -n ${KEEP:-} ]]; then mkdir -p "$KEEP" && cp -a "$app/." "$KEEP/"; fi
(cd "$out" && ls -lh "$name" && sha256sum "$name")
