"""Gõ phím vào GNOME Shell qua org.gnome.Mutter.RemoteDesktop.

Tham số: chuỗi thường gõ từng chữ; @ff0d là một keysym (Enter); ~1.5 là chờ 1,5 giây.
"""
import sys
import time

import dbus

NAME = "org.gnome.Mutter.RemoteDesktop"
bus = dbus.SessionBus()
remote = dbus.Interface(bus.get_object(NAME, "/org/gnome/Mutter/RemoteDesktop"), NAME)
session = dbus.Interface(bus.get_object(NAME, remote.CreateSession()), NAME + ".Session")
session.Start()
time.sleep(0.5)


def press(keysym):
    session.NotifyKeyboardKeysym(dbus.UInt32(keysym), True)
    time.sleep(0.015)
    session.NotifyKeyboardKeysym(dbus.UInt32(keysym), False)
    time.sleep(0.03)


for token in sys.argv[1:]:
    if token.startswith("@"):
        press(int(token[1:], 16))
    elif token.startswith("~"):
        time.sleep(float(token[1:]))
    else:
        for char in token:
            press(ord(char))
time.sleep(0.5)
