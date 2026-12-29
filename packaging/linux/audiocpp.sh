#!/usr/bin/env bash
# Dựng thư viện đọc thành tiếng (audio.cpp) đúng bản đã thử, chỉ gồm hai model Zbook dùng.
#
#   audiocpp.sh <thư mục ra>     ->  libaudiocpp.so, libgomp.so.1 và LICENSE
#
# Cần: git, cmake, g++. Có thêm glslc, libvulkan-dev và spirv-headers thì dựng kèm Vulkan, mất khoảng 10 phút thay
# vì 3. Ubuntu 22.04 không có glslc: bản dựng ở đó chỉ chạy bằng CPU. Dựng rồi thì lần sau lấy lại từ cache.
set -euo pipefail

[[ $# -eq 1 ]] || { sed -n '2,7p' "$0" | cut -c3-; exit 2; }
for need in git cmake g++; do
    command -v $need >/dev/null || { echo "Thiếu lệnh: $need" >&2; exit 1; }
done
commit=4e3880b5b575693487a72e64631bb351dc1711ab
# Đổi cờ thì đổi số này, để cache cũ không được dùng lại.
recipe=2
if command -v glslc >/dev/null; then
    vulkan=ON
else
    vulkan=OFF
    echo "Không có glslc: giọng đọc sẽ không chạy được trên card đồ họa" >&2
fi
out=$(realpath -m "$1")
cache=${XDG_CACHE_HOME:-$HOME/.cache}/zbook-packaging/audiocpp-${commit:0:12}-$recipe-vulkan$vulkan-g++$(g++ -dumpversion)

if [[ ! -f $cache/libaudiocpp.so ]]; then
    work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
    git init -q "$work/src"
    # Mã commit là hash của nội dung nên không cần kiểm thêm.
    git -C "$work/src" fetch -q --depth 1 https://github.com/0xShug0/audio.cpp "$commit"
    git -C "$work/src" checkout -q FETCH_HEAD
    # AVX2, FMA, F16C, BMI2: mọi CPU x86 từ khoảng 2015. Không dùng NATIVE, vì máy dựng không phải máy chạy.
    cmake -S "$work/src" -B "$work/build" -DCMAKE_BUILD_TYPE=Release \
        -DAUDIOCPP_DEPLOYMENT_BUILD=ON -DAUDIOCPP_BUILD_C_API=ON \
        -DAUDIOCPP_MODEL_SET=custom -DAUDIOCPP_MODELS=vieneu_v3_turbo,cohere_asr2 \
        -DENGINE_ENABLE_NATIVE_CPU=OFF -DGGML_AVX2=ON -DGGML_FMA=ON -DGGML_F16C=ON -DGGML_BMI2=ON \
        -DENGINE_ENABLE_VULKAN=$vulkan >&2
    cmake --build "$work/build" --target audiocpp -j "$(nproc)" >&2
    mkdir -p "$cache"
    cp "$work/src/LICENSE" "$cache/"
    # Không phải máy nào cũng có sẵn libgomp. Thư viện chính tìm nó ngay cạnh mình.
    cp -L "$(g++ -print-file-name=libgomp.so.1)" "$cache/libgomp.so.1"
    cp -L "$work/build/bin/libaudiocpp.so" "$cache/libaudiocpp.so.new"
    strip --strip-debug "$cache/libaudiocpp.so.new"
    mv "$cache/libaudiocpp.so.new" "$cache/libaudiocpp.so"
fi
mkdir -p "$out"
install -m755 "$cache"/lib*.so* "$out/"
install -m644 "$cache/LICENSE" "$out/"
