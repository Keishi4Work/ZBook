#!/usr/bin/env bash
# Dựng thư viện đọc thành tiếng (audio.cpp) đúng bản đã thử, chỉ gồm hai model Zbook dùng, chạy được bằng CPU và
# bằng card đồ họa qua Vulkan.
#
#   audiocpp.sh <thư mục ra>     ->  libaudiocpp.so, libgomp.so.1 và LICENSE
#
# Cần: git, cmake, g++, python3 và libvulkan-dev. Lần đầu mất khoảng 15 phút, sau đó lấy lại từ cache.
set -euo pipefail

[[ $# -eq 1 ]] || { sed -n '2,7p' "$0" | cut -c3-; exit 2; }
for need in git cmake g++ python3; do
    command -v $need >/dev/null || { echo "Thiếu lệnh: $need" >&2; exit 1; }
done
commit=4e3880b5b575693487a72e64631bb351dc1711ab
# Đổi cờ hay đổi mã commit ở dưới thì đổi số này, để cache cũ không được dùng lại.
recipe=3
out=$(realpath -m "$1")
cache=${XDG_CACHE_HOME:-$HOME/.cache}/zbook-packaging/audiocpp-${commit:0:12}-$recipe-g++$(g++ -dumpversion)

if [[ ! -f $cache/libaudiocpp.so ]]; then
    work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
    take() { # thư mục, repo trên GitHub, commit. Mã commit là hash của nội dung nên không cần kiểm thêm.
        git init -q "$work/$1"
        git -C "$work/$1" fetch -q --depth 1 "https://github.com/$2" "$3"
        git -C "$work/$1" checkout -q FETCH_HEAD
    }
    take src 0xShug0/audio.cpp "$commit"
    # Ubuntu 22.04 không có glslc và header Vulkan của nó quá cũ, nên dùng bản ghim ở mọi máy.
    # shaderc v2023.8 cùng các phần nó ghi trong DEPS, Vulkan-Headers v1.3.275, SPIRV-Headers sdk-1.4.309.
    take shaderc google/shaderc e6edd6d48fa5bdd9d176794c6810fae7f8e938e1
    take shaderc/third_party/glslang KhronosGroup/glslang a91631b260cba3f22858d6c6827511e636c2458a
    take shaderc/third_party/spirv-tools KhronosGroup/SPIRV-Tools f0cc85efdbbe3a46eae90e0f915dc1509836d0fc
    take shaderc/third_party/spirv-headers KhronosGroup/SPIRV-Headers 1c6bb2743599e6eb6f37b2969acc0aef812e32e3
    take vulkan KhronosGroup/Vulkan-Headers 217e93c664ec6704ec2d8c36fa116c1a4a1e2d40
    take spirv KhronosGroup/SPIRV-Headers 09913f088a1197aba4aefd300a876b2ebbaa3391
    # Script của shaderc gọi tên "python", nhiều máy chỉ có python3
    mkdir "$work/bin"
    ln -s "$(command -v python3)" "$work/bin/python"
    PATH=$work/bin:$PATH
    cmake -S "$work/shaderc" -B "$work/glslc" -DCMAKE_BUILD_TYPE=Release \
        -DSHADERC_SKIP_TESTS=ON -DSHADERC_SKIP_EXAMPLES=ON -DSHADERC_SKIP_COPYRIGHT_CHECK=ON \
        -DSHADERC_SKIP_INSTALL=ON >&2
    cmake --build "$work/glslc" --target glslc_exe -j "$(nproc)" >&2

    # AVX2, FMA, F16C, BMI2: mọi CPU x86 từ khoảng 2015. Không dùng NATIVE, vì máy dựng không phải máy chạy.
    cmake -S "$work/src" -B "$work/build" -DCMAKE_BUILD_TYPE=Release \
        -DAUDIOCPP_DEPLOYMENT_BUILD=ON -DAUDIOCPP_BUILD_C_API=ON \
        -DAUDIOCPP_MODEL_SET=custom -DAUDIOCPP_MODELS=vieneu_v3_turbo,cohere_asr2 \
        -DENGINE_ENABLE_NATIVE_CPU=OFF -DGGML_AVX2=ON -DGGML_FMA=ON -DGGML_F16C=ON -DGGML_BMI2=ON \
        -DENGINE_ENABLE_VULKAN=ON -DVulkan_GLSLC_EXECUTABLE="$work/glslc/glslc/glslc" \
        -DVulkan_INCLUDE_DIR="$work/vulkan/include" -DCMAKE_CXX_FLAGS="-I$work/spirv/include" >&2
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
