#!/usr/bin/env bash
# Gõ tiếng Việt tự động qua fcitx5 + Unikey trong GNOME Shell thật (Wayland), không cần màn hình hay GPU.
# Đây là đường gần nhất với máy của Keishi: app -> text-input-v3 -> GNOME Shell -> giao diện IBus của fcitx5 -> Unikey.
# Dùng: ./gnome-wayland.sh                 thử với app GTK 4 đối chứng
#       ./gnome-wayland.sh <lệnh mở app>   thử với app khác; app phải tự ghi chữ nhận được ra $ZBOOK_IME_OUT
# Cần: gnome-shell fcitx5 fcitx5-unikey python3-dbus python3-gi gir1.2-gtk-4.0 dbus
set -euo pipefail

HERE=/tmp/ime
PY="${ZBOOK_IME_PYTHON:-/usr/bin/python3.12}"
TELEX="Tieesng Vieejt nghieeng ngar, dduwowfng xuyeen Truwowfng Sown"
EXPECT="Tiếng Việt nghiêng ngả, đường xuyên Trường Sơn"

if [[ -z "${ZBOOK_IME_INNER:-}" ]]; then
  export ZBOOK_IME_INNER=1
  exec dbus-run-session -- "$0" "$@"
fi

TMP=$(mktemp -d)
export HOME="$TMP/home" XDG_RUNTIME_DIR="$TMP/run" ZBOOK_IME_OUT="$TMP/out.txt"
unset DISPLAY GTK_IM_MODULE QT_IM_MODULE XMODIFIERS XDG_CONFIG_HOME XDG_DATA_HOME
export LANG=C.UTF-8 LC_ALL=C.UTF-8 XDG_CURRENT_DESKTOP=GNOME XDG_SESSION_TYPE=wayland LIBGL_ALWAYS_SOFTWARE=1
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

# GNOME Shell cần một system bus; container không có thì dùng bus riêng.
dbus-daemon --session --nofork --address="unix:path=$TMP/run/system" >/dev/null 2>&1 & PIDS+=($!)
export DBUS_SYSTEM_BUS_ADDRESS="unix:path=$TMP/run/system"
sleep 0.5

gsettings set org.gnome.desktop.interface enable-animations false 2>/dev/null
gsettings set org.gnome.desktop.interface enable-hot-corners false 2>/dev/null
gsettings set org.gnome.desktop.peripherals.mouse accel-profile flat 2>/dev/null
gsettings set org.gnome.desktop.input-sources sources "[('xkb','us')]" 2>/dev/null
gnome-shell --headless --wayland --no-x11 --unsafe-mode --virtual-monitor 1440x900 \
  --wayland-display zbook-ime >"${ZBOOK_IME_LOG:-/dev/null}" 2>&1 & PIDS+=($!)
for _ in $(seq 60); do [[ -S "$XDG_RUNTIME_DIR/zbook-ime" ]] && break; sleep 0.5; done
export WAYLAND_DISPLAY=zbook-ime
sleep 4
fcitx5 >/dev/null 2>&1 & PIDS+=($!)
sleep 3
gdbus call --session -d org.gnome.Shell -o /org/gnome/Shell \
  -m org.gnome.Shell.Eval 'Main.overview.hide()' >/dev/null


[ -n "${UNIKEY_CONF:-}" ] && { mkdir -p $HOME/.config/fcitx5/conf; printf "$UNIKEY_CONF" > $HOME/.config/fcitx5/conf/unikey.conf; }
export SPIKE_OUT=/tmp/ime/out.log; : > $SPIKE_OUT
coproc MK { "$PY" -u /tmp/ime/mkd.py 2>/tmp/ime/mk.err; }; PIDS+=($MK_PID)
K() { local IFS=$'\t'; echo "$*" >&${MK[1]}; read -r -t 60 _ <&${MK[0]}; }
last() { echo "$1 => $(tail -1 $SPIKE_OUT)"; }
app() { : > $SPIKE_OUT; RUST_LOG=${RUST_LOG:-warn,gpui_renderer_wgpu=info} "${APP:-/tmp/ed/target/debug/spike}" >>/tmp/ime/app.log 2>&1 & AP=$!; for i in $(seq 60); do grep -q READY $SPIKE_OUT && break; sleep .5; done; sleep 1.5
  gdbus call --session -d org.gnome.Shell -o /org/gnome/Shell -m org.gnome.Shell.Eval 'global.get_window_actors().map(a=>a.meta_window).filter(w=>w.get_wm_class()=="zbook-spike").forEach(w=>w.activate(global.get_current_time()))' >/dev/null
  sleep 1; fcitx5-remote -s unikey; sleep .5; }
stop() { kill $AP; wait $AP 2>/dev/null; sleep .7; }
shot() { gdbus call --session -d org.gnome.Shell -o /org/gnome/Shell -m org.gnome.Shell.Eval "const S=imports.gi.Shell;" >/dev/null; }
: > /tmp/ime/app.log
echo "remote=$(fcitx5-remote) $(fcitx5-remote -n)"
set +e
source "$1"
kill $AP 2>/dev/null
