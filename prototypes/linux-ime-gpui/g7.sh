app
K "click:330,400"
K "ddax gox "; K "Kyf vongj" "click:330,198"; last "A. click trong editor"
stop; app; K "click:330,400"; K "ddi nghieeng"
gdbus call --session -d org.gnome.Shell -o /org/gnome/Shell -m org.gnome.Shell.Eval 'Main.overview.show()' >/dev/null; sleep 1; last "M1. rời cửa sổ khi ghép"
gdbus call --session -d org.gnome.Shell -o /org/gnome/Shell -m org.gnome.Shell.Eval 'Main.overview.hide()' >/dev/null; sleep 1; K " vaaf "; last "M2. quay lại gõ"
stop; app
K "tieesng vieejt ddepj "; last "C. trước undo"; for i in 1 2 3; do K "^z"; last "   undo $i"; done; K "^y"; last "   redo"
