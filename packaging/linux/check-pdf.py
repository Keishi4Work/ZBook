#!/usr/bin/env python3
"""Zbook vừa mở với một thư mục PDF: nhấn Enter ở hộp đặt tên project, rồi chờ app trích được chữ.

Đạt nghĩa là kho mở được, worker chạy và nạp được PDFium. Đọc kho trong $HOME.
Chạy qua ZBOOK_IME_THEN của prototypes/ime-linux/gnome-wayland.sh.
"""
import pathlib
import sqlite3
import subprocess
import sys
import time

DATA = pathlib.Path.home() / ".local/share/zbook"
KEYS = pathlib.Path(__file__).resolve().parents[2] / "prototypes/ime-linux/mutter_keys.py"


def rows(name, sql):
    try:
        db = sqlite3.connect(f"file:{DATA / name}?mode=ro", uri=True)
        try:
            return db.execute(sql).fetchall()
        finally:
            db.close()
    except sqlite3.Error:
        return []


deadline = time.monotonic() + 30
while time.monotonic() < deadline:
    if any(state == "ready" for state, _ in rows("text.db", "SELECT state, count(*) FROM page GROUP BY 1")):
        print("Đọc được PDF")
        sys.exit(0)
    if rows("zbook.db", "SELECT 1 FROM project"):
        time.sleep(0.5)
    else:
        # Phím Shift trước: GNOME Shell không màn hình chỉ báo có bàn phím khi phím đầu tiên tới.
        subprocess.run([sys.executable, KEYS, "@ffe1", "~1", "@ff0d", "~1.5"], check=True)

print("Sau 30 giây chưa đọc được trang nào", file=sys.stderr)
print("project:", rows("zbook.db", "SELECT name FROM project"), file=sys.stderr)
print("doc:", rows("zbook.db", "SELECT title, state FROM doc"), file=sys.stderr)
for log in DATA.glob("logs/*"):
    print(log.read_text(errors="replace")[-2000:], file=sys.stderr)
sys.exit(1)
