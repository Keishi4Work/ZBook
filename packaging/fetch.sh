# shellcheck shell=bash
# Dùng chung cho các script đóng gói: tải một file đã ghim SHA-256, giữ trong cache, in ra đường dẫn.
cache=${XDG_CACHE_HOME:-$HOME/.cache}/zbook-packaging

fetch() { # tên url sha256
    local f=$cache/$1-${3:0:12}
    mkdir -p "$cache"
    [[ -f $f ]] || curl -fsSL --retry 3 -o "$f" "$2" || { rm -f "$f"; return 1; }
    # Kiểm cả bản trong cache. Trong $(…) bash tắt "set -e", nên phải tự thoát.
    echo "$3  $f" | sha256sum -c --quiet >&2 || { rm -f "$f"; echo "Sai SHA-256: $2" >&2; return 1; }
    chmod +x "$f"
    echo "$f"
}
