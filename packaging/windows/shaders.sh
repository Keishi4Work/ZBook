#!/usr/bin/env bash
# Biên dịch shader của GPUI trên Linux. GPUI đòi fxc.exe, chỉ có trên Windows; ở đây dùng đúng trình biên dịch đó
# (d3dcompiler_47.dll của Microsoft, lấy từ gói Electron) chạy bằng Wine.
#
#   shaders.sh <thư mục ra>      ->  16 file .cso, trỏ GPUI_SHADERS_DIR vào đó khi build
set -euo pipefail

[[ $# -eq 1 ]] || { sed -n '2,6p' "$0" | cut -c3-; exit 2; }
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=../fetch.sh
. "$here/../fetch.sh"
out=$(realpath -m "$1")
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
mkdir -p "$out"

source=$(cargo metadata --locked --format-version 1 --manifest-path "$here/../../Cargo.toml" |
    python3 -c 'import json,sys,os
found = [p for p in json.load(sys.stdin)["packages"] if p["name"] == "gpui_renderer_d3d11"]
assert len(found) == 1, found
print(os.path.dirname(found[0]["manifest_path"]) + "/src/shaders.hlsl")')
electron=$(fetch electron-45.8.2.zip https://github.com/electron/electron/releases/download/v45.8.2/electron-v45.8.2-win32-x64.zip \
    995589212d0daceb6e37e828dcc565765c343aba9bf2b7acbc4f912c8b1be3b3)
unzip -q -j "$electron" d3dcompiler_47.dll -d "$work"
x86_64-w64-mingw32-gcc-posix -O2 -o "$work/hlslc.exe" "$here/hlslc.c" -luuid
cp "$source" "$work/shaders.hlsl"
cd "$work"
# Đúng danh sách và cờ trong build.rs của gpui_renderer_d3d11. Môi trường sạch vì Wine 9 sập với vài biến lạ.
for module in quad opaque_quad shadow path_tile underline monochrome_sprite subpixel_sprite polychrome_sprite; do
    for stage in vertex:vs fragment:ps; do
        env -i PATH=/usr/bin:/bin HOME="$work" LC_ALL=C.UTF-8 WINEDEBUG=-all WINEPREFIX="$work/wine" \
            WINEDLLOVERRIDES="d3dcompiler_47=n;mscoree=;mshtml=" \
            wine hlslc.exe shaders.hlsl "${module}_${stage%:*}" "${stage#*:}_4_1" "${module}_${stage#*:}.cso"
        head -c 4 "${module}_${stage#*:}.cso" | grep -q DXBC
    done
done
WINEPREFIX="$work/wine" wineserver -k || true
cp ./*.cso "$out/"
