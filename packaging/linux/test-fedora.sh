#!/usr/bin/env bash
# Cài, chạy và gỡ các gói trên một Fedora mới. Chạy bằng root trong container dùng một lần:
#
#   podman run --rm --device /dev/fuse --cap-add SYS_ADMIN --security-opt label=disable \
#       -v "$PWD":/src -w /src fedora:latest packaging/linux/test-fedora.sh dist
#
# Bài gõ chạy khi có AppImage của spikes: GNOME Shell không màn hình, fcitx5-unikey thật.
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
dist=$(realpath "${1:-dist}")
shopt -s nullglob
rpms=("$dist"/zbook-*.rpm) apps=("$dist"/Zbook-[0-9]*.AppImage) spikes=("$dist"/Zbook-spikes-*.AppImage)
say() { printf '\n== %s\n' "$*"; }
[[ -f /.dockerenv || -f /run/.containerenv || ${CI:-} == true ]] || { echo "Chỉ chạy trong container dùng một lần" >&2; exit 2; }
(( ${#rpms[@]} + ${#apps[@]} + ${#spikes[@]} )) || { echo "Không có gói nào trong $dist" >&2; exit 2; }
cat /etc/fedora-release

if (( ${#rpms[@]} )); then
    say "Cài ${rpms[0]##*/}"
    rpm -qp --requires "${rpms[0]}"
    dnf install -y -q --setopt=install_weak_deps=False "${rpms[0]}" xdg-utils desktop-file-utils
    [[ -f /usr/lib/zbook/runtime/pdfium/libpdfium.so ]]
    voice=(/usr/lib/zbook/runtime/audiocpp/libaudiocpp.so /usr/lib/zbook/runtime/onnxruntime/libonnxruntime.so)
    if ldd "${voice[@]}" | grep 'not found'; then exit 1; fi
    llama=/usr/lib/zbook/runtime/llama
    if ldd /usr/bin/zbook /usr/lib/zbook/runtime/pdfium/libpdfium.so $llama/llama-server $llama/*.so* | grep 'not found'; then exit 1; fi
    $llama/llama-server --version
    desktop-file-validate /usr/share/applications/io.github.keishi4work.Zbook.desktop
    # Fedora tự cập nhật bảng MIME khi cài file .desktop.
    [[ $(xdg-mime query default x-scheme-handler/zbook) == io.github.keishi4work.Zbook.desktop ]]
    # Gói gợi ý viết sai tên thì dnf im lặng bỏ qua, nên phải tự hỏi kho.
    for goi in $(rpm -qp --recommends "${rpms[0]}"); do
        [[ -n $(dnf repoquery -q "$goi") ]] || { echo "Fedora không có gói $goi" >&2; exit 1; }
    done
    echo "ĐẠT: cài và nhận zbook://"
fi

if (( ${#rpms[@]} + ${#apps[@]} + ${#spikes[@]} )); then
    say "Gói cần để mở cửa sổ và gõ thử (Fedora Workstation có sẵn, trừ fcitx5)"
    dnf install -y -q --setopt=install_weak_deps=False gnome-shell mesa-vulkan-drivers mesa-dri-drivers vulkan-loader \
        fontconfig google-noto-sans-fonts fuse3 dbus-daemon glib2 gsettings-desktop-schemas \
        python3-dbus python3-gobject fcitx5 fcitx5-unikey procps-ng
fi

window() { # tên, lệnh mở app
    say "Mở cửa sổ và đọc một PDF: $1"
    local pdf; pdf=$(mktemp -d)
    cp "$here/../../tests/fixtures/chu-viet.pdf" "$pdf/"
    ZBOOK_IME_OPEN_ONLY=io.github.keishi4work.Zbook ZBOOK_IME_THEN=$here/check-pdf.py ZBOOK_IME_LOG=/tmp/shell.log \
        "$here/../../prototypes/ime-linux/gnome-wayland.sh" "$2" "$pdf" || { tail -40 /tmp/shell.log; exit 1; }
}

if (( ${#rpms[@]} )); then
    window .rpm /usr/bin/zbook
    dnf remove -y -q zbook
    if [[ -e /usr/bin/zbook || -e /usr/lib/zbook ]]; then echo "Còn sót file sau khi gỡ" >&2; exit 1; fi
    echo "ĐẠT: gỡ sạch"
fi

if (( ${#apps[@]} )); then
    chmod +x "${apps[0]}"
    window "${apps[0]##*/}" "${apps[0]}"
    say "Đăng ký ${apps[0]##*/} cho người dùng"
    "${apps[0]}" --install-desktop
    grep '^Exec=' ~/.local/share/applications/io.github.keishi4work.Zbook.desktop
    "${apps[0]}" --remove-desktop
    [[ ! -e ~/.local/share/applications/io.github.keishi4work.Zbook.desktop ]]
fi

if (( ${#spikes[@]} )); then
    say "Gõ tiếng Việt vào ${spikes[0]##*/}"
    chmod +x "${spikes[0]}"
    ZBOOK_IME_WAIT=${ZBOOK_IME_WAIT:-8} ZBOOK_IME_LOG=/tmp/shell.log \
        "$here/../../prototypes/ime-linux/gnome-wayland.sh" "${spikes[0]}" || {
        tail -40 /tmp/shell.log
        exit 1
    }
fi
