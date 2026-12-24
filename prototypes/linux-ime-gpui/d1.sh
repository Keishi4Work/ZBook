app
GSK_RENDERER=cairo $PY /tmp/ime2/src.py >/tmp/ime2/src.log 2>&1 & PIDS+=($!)
sleep 4
ev() { gdbus call --session -d org.gnome.Shell -o /org/gnome/Shell -m org.gnome.Shell.Eval "$1"; }
ev 'const W=global.get_window_actors().map(a=>a.meta_window); W.forEach(w=>{ if(w.get_title()=="src") w.move_frame(true,20,60); else if (w.get_wm_class()=="zbook-spike") w.move_frame(true,500,60);}); W.map(w=>[w.get_wm_class(),w.get_title(),w.get_frame_rect().x,w.get_frame_rect().y].join()).join(" | ")'
sleep 1
K "drag:150,170,900,300"
K "~1"
grep DROP $SPIKE_OUT
gdbus call --session -d org.gnome.Shell.Screenshot -o /org/gnome/Shell/Screenshot -m org.gnome.Shell.Screenshot.Screenshot false false /tmp/ime2/shot.png >/dev/null
