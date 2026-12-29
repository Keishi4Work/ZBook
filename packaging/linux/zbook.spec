# Đóng gói binary đã build sẵn. Không gọi trực tiếp: dùng package.sh.
%global appid io.github.keishi4work.Zbook
# Thư viện riêng (PDFium, llama.cpp, audio.cpp, ONNX Runtime) không phải là thứ gói khác được dựa vào,
# và không đòi hệ thống cung cấp chúng.
%global __provides_exclude_from ^%{_prefix}/lib/zbook/.*$
%global __requires_exclude ^lib(pdfium|llama|ggml|mtmd|audiocpp|onnxruntime|gomp).*$
%global _binary_payload w12.zstdio
%global debug_package %{nil}
%global __strip /bin/true
%global _build_id_links none
# Bộ xử lý thêm của bản phân phối không được sửa binary đã thử.
%global __os_install_post %{nil}

Name:           zbook
Version:        %{zversion}
Release:        %{zrelease}
Summary:        Đọc PDF, ghi chú và kiểm tra ý hiểu, chạy trên máy
License:        LicenseRef-Zbook
URL:            https://github.com/Keishi4Work/ZBook
ExclusiveArch:  x86_64

# GPUI nạp các thư viện này bằng dlopen nên rpm không tự thấy.
Requires:       libwayland-client.so.0()(64bit)
Requires:       libvulkan.so.1()(64bit)
Requires:       hicolor-icon-theme
# OCR. Thiếu thì đọc và ghi chú vẫn chạy.
Recommends:     tesseract
Recommends:     tesseract-langpack-vie
Recommends:     tesseract-langpack-eng

%description
App desktop để học quanh PDF, chạy hoàn toàn trên máy: mở nhiều PDF theo
project, tìm trong mọi file, ghi chú markdown cạnh trang đang đọc.

%install
cp -a %{zroot}/. %{buildroot}/

%files
%{_bindir}/zbook
%{_prefix}/lib/zbook
%{_datadir}/applications/%{appid}.desktop
%{_datadir}/icons/hicolor/*/apps/%{appid}.*
