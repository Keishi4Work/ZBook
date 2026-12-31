#!/usr/bin/env bash
# GCC của MinGW cho cargo. Mã nguồn FDK AAC tưởng x86_64 không phải MSVC thì `long` dài 8 byte, nên khai báo trùng
# hàm. Báo `__LP64__` thì nó dùng `int` cho kiểu 32 bit, đúng với Windows. Chỉ áp cho riêng thư viện đó.
for arg; do
    case $arg in aac/lib*.cpp) exec x86_64-w64-mingw32-gcc-posix -D__LP64__ "$@" ;; esac
done
exec x86_64-w64-mingw32-gcc-posix "$@"
