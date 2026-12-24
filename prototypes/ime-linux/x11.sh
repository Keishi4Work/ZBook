#!/usr/bin/env bash
# Gõ tiếng Việt tự động qua bộ gõ thật (fcitx5 + Unikey) trên X11 ảo, không cần màn hình.
# Dùng: ./x11.sh                      thử với xterm
#       ./x11.sh <lệnh mở app>        thử với app khác; app phải tự ghi chữ nhận được ra $ZBOOK_IME_OUT
# Cần: fcitx5 fcitx5-unikey xdotool xvfb openbox xterm dbus-x11
set -euo pipefail

TELEX="Tieesng Vieejt nghieeng ngar, dduwowfng xuyeen Truwowfng Sown"
EXPECT="Tiếng Việt nghiêng ngả, đường xuyên Trường Sơn"

if [[ -z "${ZBOOK_IME_INNER:-}" ]]; then
  export ZBOOK_IME_INNER=1
  exec dbus-run-session -- "$0" "$@"
fi

TMP=$(mktemp -d)
export HOME="$TMP/home" XDG_RUNTIME_DIR="$TMP/run" ZBOOK_IME_OUT="$TMP/out.txt"
export DISPLAY="${ZBOOK_IME_DISPLAY:-:77}" XMODIFIERS=@im=fcitx LANG=C.UTF-8 LC_ALL=C.UTF-8
unset WAYLAND_DISPLAY
mkdir -p "$HOME/.config/fcitx5" "$XDG_RUNTIME_DIR"
chmod 700 "$XDG_RUNTIME_DIR"
cat > "$HOME/.config/fcitx5/profile" <<'P'
[Groups/0]
Name=Default
Default Layout=us
DefaultIM=unikey

[Groups/0/Items/0]
Name=keyboard-us
Layout=

[Groups/0/Items/1]
Name=unikey
Layout=

[GroupOrder]
0=Default
P

PIDS=()
cleanup() { kill "${PIDS[@]}" 2>/dev/null || true; wait 2>/dev/null || true; rm -rf "$TMP"; }
trap cleanup EXIT

Xvfb "$DISPLAY" -screen 0 1440x900x24 >/dev/null 2>&1 & PIDS+=($!)
sleep 1
openbox >/dev/null 2>&1 & PIDS+=($!)
fcitx5 --disable=wayland,waylandim >"$TMP/fcitx.log" 2>&1 & PIDS+=($!)
sleep 3

if [[ $# -gt 0 ]]; then "$@" & else xterm -u8 -e sh -c 'cat > "$ZBOOK_IME_OUT"' 2>/dev/null & fi
APP=$!; PIDS+=("$APP")
sleep "${ZBOOK_IME_WAIT:-3}"

WIN=$(xdotool search --onlyvisible --name '.+' | tail -1)
xdotool windowfocus "$WIN"
sleep 0.5
fcitx5-remote -s unikey
sleep 0.5
xdotool type --delay "${ZBOOK_IME_DELAY:-30}" "$TELEX "
xdotool key Return
sleep 1
[[ $# -gt 0 ]] || { xdotool key ctrl+d; sleep 0.5; }

GOT=$(head -1 "$ZBOOK_IME_OUT" | sed 's/ *$//')
echo "Mong đợi: $EXPECT"
echo "Nhận được: $GOT"
[[ "$GOT" == "$EXPECT" ]] && echo "ĐẠT" || { echo "HỎNG"; exit 1; }
