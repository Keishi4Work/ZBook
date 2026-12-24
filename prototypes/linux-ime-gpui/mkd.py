"""Gõ/click vào GNOME Shell. chuỗi: gõ; @keysym hex; ~giây; ^z: Ctrl+z; click:x,y (toạ độ màn hình, đi từ góc trái trên)."""
import sys,time,dbus,os
N="org.gnome.Mutter.RemoteDesktop";bus=dbus.SessionBus()
r=dbus.Interface(bus.get_object(N,"/org/gnome/Mutter/RemoteDesktop"),N)
s=dbus.Interface(bus.get_object(N,r.CreateSession()),N+".Session");s.Start();time.sleep(.5)
D=float(os.environ.get("KEY_GAP",".03"))
def k(v,d): s.NotifyKeyboardKeysym(dbus.UInt32(v),d)
def press(v): k(v,True);time.sleep(D/2);k(v,False);time.sleep(D)
def do(t):
    if t.startswith("@"):press(int(t[1:],16))
    elif t.startswith("~"):time.sleep(float(t[1:]))
    elif t.startswith("^"):k(0xffe3,True);time.sleep(.02);press(ord(t[1]));k(0xffe3,False);time.sleep(.05)
    elif t.startswith("click:"):
        x,y=map(float,t[6:].split(","))
        s.NotifyPointerMotionRelative(5000.,5000.);time.sleep(.05)
        s.NotifyPointerMotionRelative(x-1439,y-899);time.sleep(.1)
        s.NotifyPointerButton(272,True);time.sleep(.03);s.NotifyPointerButton(272,False);time.sleep(.3)
    elif t.startswith("drag:"):
        x,y,x2,y2=map(float,t[5:].split(","))
        s.NotifyPointerMotionRelative(5000.,5000.);time.sleep(.05);s.NotifyPointerMotionRelative(x-1439,y-899);time.sleep(.3)
        s.NotifyPointerButton(272,True);time.sleep(.2)
        for i in range(30):s.NotifyPointerMotionRelative((x2-x)/30,(y2-y)/30);time.sleep(.03)
        time.sleep(.5);s.NotifyPointerButton(272,False);time.sleep(.5)
    else:
        for c in t:press(ord(c))

press(0xffe1)
for line in sys.stdin:
    for t in line.rstrip("\n").split("\t"): do(t)
    time.sleep(float(os.environ.get("LINE_GAP",".4")));print("ok",flush=True)
