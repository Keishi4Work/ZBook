#!/usr/bin/env bash
# Dựng thư viện đọc thành tiếng (audio.cpp) đúng bản đã thử, chỉ gồm hai model Zbook dùng, chạy được bằng CPU và
# bằng card đồ họa qua Vulkan.
#
#   audiocpp.sh <thư mục ra>             ->  libaudiocpp.so, libgomp.so.1 và LICENSE
#   audiocpp.sh <thư mục ra> windows     ->  audiocpp.dll và LICENSE, dựng bằng MinGW
#
# Cần: git, cmake, g++, python3 và libvulkan-dev; bản Windows cần MinGW thay cho libvulkan-dev. Lần đầu mất khoảng
# 15 phút, sau đó lấy lại từ cache.
set -euo pipefail

system=${2:-linux} here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
[[ $# -ge 1 && ( $system == linux || $system == windows ) ]] || { sed -n '2,8p' "$0" | cut -c3-; exit 2; }
if [[ $system == windows ]]; then
    cxx=x86_64-w64-mingw32-g++-posix lib=audiocpp.dll strip=x86_64-w64-mingw32-strip
else
    cxx=g++ lib=libaudiocpp.so strip=strip
fi
for need in git cmake g++ python3 $cxx; do
    command -v $need >/dev/null || { echo "Thiếu lệnh: $need" >&2; exit 1; }
done
commit=4e3880b5b575693487a72e64631bb351dc1711ab
# Đổi cờ hay đổi mã commit ở dưới thì đổi số này, để cache cũ không được dùng lại.
recipe=3
out=$(realpath -m "$1")
cache=${XDG_CACHE_HOME:-$HOME/.cache}/zbook-packaging/audiocpp-${commit:0:12}-$recipe-g++$(g++ -dumpversion)
[[ $system == linux ]] || cache+=-$system-$($cxx -dumpversion)

if [[ ! -f $cache/$lib ]]; then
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

    target=() flags=
    if [[ $system == windows ]]; then
        cat > "$work/mingw.cmake" <<'CMAKE'
set(CMAKE_SYSTEM_NAME Windows)
set(CMAKE_SYSTEM_PROCESSOR x86_64)
set(CMAKE_C_COMPILER x86_64-w64-mingw32-gcc-posix)
set(CMAKE_CXX_COMPILER x86_64-w64-mingw32-g++-posix)
set(CMAKE_RC_COMPILER x86_64-w64-mingw32-windres)
set(CMAKE_FIND_ROOT_PATH_MODE_PROGRAM NEVER)
CMAKE
        x86_64-w64-mingw32-gcc-posix -O2 -c -o "$work/vulkan.o" "$here/../windows/vulkan-shim.c"
        x86_64-w64-mingw32-gcc-ar-posix rcs "$work/libvulkan-1.a" "$work/vulkan.o"
        # libstdc++ của MinGW đã định nghĩa NOMINMAX với giá trị khác, và mã nguồn bật -pedantic-errors
        grep -rl '^#define NOMINMAX$' "$work/src/src" "$work/src/include" |
            xargs sed -i 's/^#define NOMINMAX$/#undef NOMINMAX\n&/'
        # OpenMP của MinGW chờ nhau bằng semaphore, chậm hơn nhiều lần: ggml dùng luồng của nó, và giữ luồng lại giữa các
        # lần tính thay vì tạo mới vài trăm lần mỗi giây
        sed -i 's/\r$//' "$work/src/external/ggml/src/ggml-cpu/ggml-cpu.c"
        patch -s -d "$work/src/external/ggml" -p1 < "$here/../windows/ggml-pool.patch"
        # Thư viện C++, OpenMP và luồng nằm luôn trong DLL, không phải kèm thêm file nào
        # GCC trên Windows không căn ngăn xếp theo 32 byte (lỗi 54412 của GCC), nên lệnh AVX đòi căn lề làm sập
        # tiến trình: bảo assembler đổi hết sang bản không đòi.
        flags="-Wa,-muse-unaligned-vector-move"
        # Header của MinGW có bản cho tiến trình mà thiếu bản cho luồng; hai kiểu giống hệt nhau
        flags+=" -DTHREAD_POWER_THROTTLING_STATE=PROCESS_POWER_THROTTLING_STATE"
        flags+=" -DTHREAD_POWER_THROTTLING_CURRENT_VERSION=1 -DTHREAD_POWER_THROTTLING_EXECUTION_SPEED=1"
        target=(-DCMAKE_TOOLCHAIN_FILE="$work/mingw.cmake" -DVulkan_LIBRARY="$work/libvulkan-1.a"
            -DGGML_OPENMP=OFF -DOpenMP_gomp_LIBRARY="$($cxx -print-file-name=libgomp.a)"
            -DCMAKE_SHARED_LINKER_FLAGS=-static -DCMAKE_C_FLAGS="$flags")
    fi
    # AVX2, FMA, F16C, BMI2: mọi CPU x86 từ khoảng 2015. Không dùng NATIVE, vì máy dựng không phải máy chạy.
    cmake -S "$work/src" -B "$work/build" -DCMAKE_BUILD_TYPE=Release \
        -DAUDIOCPP_DEPLOYMENT_BUILD=ON -DAUDIOCPP_BUILD_C_API=ON \
        -DAUDIOCPP_MODEL_SET=custom -DAUDIOCPP_MODELS=vieneu_v3_turbo,cohere_asr2 \
        -DENGINE_ENABLE_NATIVE_CPU=OFF -DGGML_AVX2=ON -DGGML_FMA=ON -DGGML_F16C=ON -DGGML_BMI2=ON \
        -DENGINE_ENABLE_VULKAN=ON -DVulkan_GLSLC_EXECUTABLE="$work/glslc/glslc/glslc" \
        -DVulkan_INCLUDE_DIR="$work/vulkan/include" -DCMAKE_CXX_FLAGS="-I$work/spirv/include $flags" \
        ${target[@]+"${target[@]}"} >&2
    cmake --build "$work/build" --target audiocpp -j "$(nproc)" >&2
    mkdir -p "$cache"
    cp "$work/src/LICENSE" "$cache/"
    if [[ $system == linux ]]; then
        # Không phải máy nào cũng có sẵn libgomp. Thư viện chính tìm nó ngay cạnh mình.
        cp -L "$(g++ -print-file-name=libgomp.so.1)" "$cache/libgomp.so.1"
    fi
    # MinGW thêm "lib" vào trước tên DLL
    cp -L "$work/build/bin/lib${lib#lib}" "$cache/$lib.new"
    $strip --strip-debug "$cache/$lib.new"
    mv "$cache/$lib.new" "$cache/$lib"
fi
mkdir -p "$out"
find "$cache" -maxdepth 1 -type f -exec install -m755 -t "$out" {} +
chmod 644 "$out/LICENSE"
