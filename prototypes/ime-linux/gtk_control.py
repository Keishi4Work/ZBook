"""App đối chứng GTK 4: ghi chữ trong ô nhập ra $ZBOOK_IME_OUT, in sự kiện bộ gõ ra stdout."""
import os

import gi

gi.require_version("Gtk", "4.0")
from gi.repository import GLib, Gtk


def activate(app):
    window = Gtk.ApplicationWindow(application=app, default_width=600, default_height=300)
    view = Gtk.TextView()
    window.set_child(view)
    window.present()
    buffer = view.get_buffer()

    def dump():
        text = buffer.get_text(buffer.get_start_iter(), buffer.get_end_iter(), True)
        with open(os.environ["ZBOOK_IME_OUT"], "w", encoding="utf-8") as out:
            out.write(text)
        return True

    GLib.timeout_add(100, dump)
    view.connect("preedit-changed", lambda _view, text: print("ghép", repr(text), flush=True))
    buffer.connect("insert-text", lambda _b, _i, text, _n: print("chốt", repr(text), flush=True))


app = Gtk.Application(application_id="vn.zbook.ImeControl")
app.connect("activate", activate)
app.run([])
