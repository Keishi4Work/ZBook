
import gi
gi.require_version("Gtk","4.0")
from gi.repository import Gtk,Gdk,Gio,GObject
def act(a):
    w=Gtk.ApplicationWindow(application=a,default_width=300,default_height=200,title="src")
    l=Gtk.Label(label="KEO TOI");l.set_hexpand(True);l.set_vexpand(True)
    d=Gtk.DragSource(actions=Gdk.DragAction.COPY)
    fl=Gdk.FileList.new_from_list([Gio.File.new_for_path("/tmp/ime2/Giáo trình xác suất.pdf"),Gio.File.new_for_path("/tmp/ime2/b.pdf")])
    d.set_content(Gdk.ContentProvider.new_for_value(fl))
    l.add_controller(d);w.set_child(l);w.present()
a=Gtk.Application(application_id="t.src");a.connect("activate",act);a.run()
