"""Bộ icon của Zbook. Nguồn duy nhất: sửa ở đây, chạy `python3 design/icons.py`, rồi `cargo xtask gen-theme`.

Ngôn ngữ hình (docs/06-ui-design.md mục 7):
- Lưới 24, vùng vẽ 3,5 đến 20,5. App tự đổi độ dày nét để luôn là 1,5 px.
- Nét đầu tròn, khung bo 3. Tờ giấy có một góc vát 45 độ, không vẽ nếp gấp.
- Sách, sổ và khung có "gáy": một vạch dọc bên trái.
- Đồ vật và trạng thái có một mảng "giấy" tô nhạt; kính, ký hiệu (mũi tên, dấu, chữ) và nút cửa sổ chỉ có nét.
Tên file là tên ý nghĩa mà code gọi, giữ ổn định khi vẽ lại hình.
"""
import os

OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), 'icons')
TINT = '.13'


def line(d): return f'<path d="{d}"/>'
def tint(d): return f'<path d="{d}" fill="currentColor" fill-opacity="{TINT}" stroke="none"/>'
def both(d): return tint(d) + line(d)
def disc(x, y, r): return f'<circle cx="{x}" cy="{y}" r="{r}"/>'
def disc_tint(x, y, r): return f'<circle cx="{x}" cy="{y}" r="{r}" fill="currentColor" fill-opacity="{TINT}"/>'
def dot(x, y, r=1.35): return f'<circle cx="{x}" cy="{y}" r="{r}" fill="currentColor" stroke="none"/>'
def box(x, y, w, h, r=3): return f'M{x + r} {y}h{w - 2 * r}a{r} {r} 0 0 1 {r} {r}v{h - 2 * r}a{r} {r} 0 0 1-{r} {r}h-{w - 2 * r}a{r} {r} 0 0 1-{r}-{r}v-{h - 2 * r}a{r} {r} 0 0 1 {r}-{r}z'


# ---------- hình dùng chung ----------
RING = disc_tint(12, 12, 8.5)
PAGE = both('M14 3.5H8a3 3 0 0 0-3 3v11a3 3 0 0 0 3 3h8a3 3 0 0 0 3-3v-9z')
# Tờ giấy chừa góc dưới phải cho ký hiệu.
PAGE_CUT = (tint('M14 3.5H8a3 3 0 0 0-3 3v11a3 3 0 0 0 3 3h3v-6.5a3 3 0 0 1 3-3h5v-2.5z')
            + line('M19 10.5v-2l-5-5H8a3 3 0 0 0-3 3v11a3 3 0 0 0 3 3h3'))
BOOK = both(box(4.5, 3.5, 15, 17)) + line('M8.5 3.5v17')
FOLDER = 'M3.5 7.5A2.5 2.5 0 0 1 6 5h3.2a2.5 2.5 0 0 1 1.8.8l1.4 1.5H18a2.5 2.5 0 0 1 2.5 2.5v7a2.7 2.7 0 0 1-2.7 2.7H6.2a2.7 2.7 0 0 1-2.7-2.7z'
CORNERS = line('M3.5 8.5v-2a3 3 0 0 1 3-3h2M15.5 3.5h2a3 3 0 0 1 3 3v2M20.5 15.5v2a3 3 0 0 1-3 3h-2M8.5 20.5h-2a3 3 0 0 1-3-3v-2')
BUBBLE = both('M6.5 4h11a3 3 0 0 1 3 3v7.2a3 3 0 0 1-3 3h-4.8L8 20.7v-3.5H6.5a3 3 0 0 1-3-3V7a3 3 0 0 1 3-3z')
FRAME = box(3.5, 4.5, 17, 15)
PEN = 'M4.5 19.5l.9-4.1L15.7 5.1a2.26 2.26 0 0 1 3.2 3.2L8.6 18.6z'
QUESTION = line('M9.7 9.7a2.3 2.3 0 1 1 3.5 2c-.8.5-1.2.9-1.2 1.8') + dot(12, 16.4, 1.2)
SPREAD_L = 'M12 7.2C10.4 5.6 8 5 5 5a1.5 1.5 0 0 0-1.5 1.5v9.8A1.5 1.5 0 0 0 5 17.8c3 0 5.4.6 7 2.2z'
SPREAD_R = 'M12 7.2C13.6 5.6 16 5 19 5a1.5 1.5 0 0 1 1.5 1.5v9.8a1.5 1.5 0 0 1-1.5 1.5c-3 0-5.4.6-7 2.2'
TRAY = line('M4 15.5v1.8a3 3 0 0 0 3 3h10a3 3 0 0 0 3-3v-1.8')
HEAD = line('M4 6v12M11.5 6v12M4 12h7.5')

ICONS = {
    # ---------- app ----------
    'zbook': PAGE + line('M9.2 11.2h5.6l-5.6 5.6h5.6'),
    'house': both('M3.5 11.4a2.5 2.5 0 0 1 .9-1.9l6-5.1a2.5 2.5 0 0 1 3.2 0l6 5.1a2.5 2.5 0 0 1 .9 1.9v6.1a3 3 0 0 1-3 3h-11a3 3 0 0 1-3-3z') + line('M12 20.5v-5.5'),
    'library': both(box(3.5, 4, 4.7, 16.5, 1.2)) + line(box(8.2, 7.5, 4.7, 13, 1.2)) + line('M15.1 7.4l2.5-.7a1.2 1.2 0 0 1 1.5.9l2.7 10.6a1.2 1.2 0 0 1-.9 1.5l-2.4.6a1.2 1.2 0 0 1-1.5-.9L14.3 8.9a1.2 1.2 0 0 1 .8-1.5z'),
    'layout-grid': both(box(4, 4, 6.5, 6.5, 1.8)) + line(box(13.5, 4, 6.5, 6.5, 1.8)) + line(box(4, 13.5, 6.5, 6.5, 1.8)) + line(box(13.5, 13.5, 6.5, 6.5, 1.8)),
    'settings': line('M10.4 3.7a3.2 3.2 0 0 1 3.2 0l4.8 2.8a3.2 3.2 0 0 1 1.6 2.8v5.4a3.2 3.2 0 0 1-1.6 2.8l-4.8 2.8a3.2 3.2 0 0 1-3.2 0l-4.8-2.8A3.2 3.2 0 0 1 4 14.7V9.3a3.2 3.2 0 0 1 1.6-2.8z') + disc(12, 12, 3.2),
    'sliders-horizontal': line('M3.5 7.5h8M17.5 7.5h3M3.5 16.5h3M12.5 16.5h8') + disc_tint(14.5, 7.5, 2.8) + disc_tint(9.5, 16.5, 2.8),
    'panel-left': tint('M9 4.5H6.5a3 3 0 0 0-3 3v9a3 3 0 0 0 3 3H9z') + line(FRAME) + line('M9 4.5v15'),
    'columns-2': tint('M12 4.5h5.5a3 3 0 0 1 3 3v9a3 3 0 0 1-3 3H12z') + line(FRAME) + line('M12 4.5v15'),

    # ---------- file ----------
    'file-text': PAGE + line('M9 12h6M9 16h3.5'),
    'file-plus': PAGE_CUT + line('M17.5 14v7M14 17.5h7'),
    'file-check': PAGE_CUT + line('m14 17.7 2.4 2.4 4.6-4.9'),
    'file-down': PAGE_CUT + line('M17.5 13.5v7M14.5 17.7l3 3 3-3'),
    'file-x': PAGE_CUT + line('m14.8 14.8 5.6 5.6M20.4 14.8l-5.6 5.6'),
    'file-search': PAGE_CUT + disc(16.3, 16.3, 2.9) + line('m18.5 18.5 2.5 2.5'),
    'file-question': PAGE + line('M10 11.2a2 2 0 1 1 3.1 1.7c-.8.5-1.1.8-1.1 1.5') + dot(12, 17.2, 1.1),
    'scroll-text': tint('M7.5 4h8a2.5 2.5 0 0 1 2.5 2.5v8.5H10v2.7a2.3 2.3 0 0 1-4.6 0V6.2z') + line('M18 15V6.5A2.5 2.5 0 0 0 15.5 4h-7.6a2.5 2.5 0 0 0-2.5 2.5v11a2.5 2.5 0 0 0 2.5 2.5H18a2.5 2.5 0 0 0 2.5-2.5V15H10.4v2.5a2.5 2.5 0 0 1-2.5 2.5') + line('M9 8h5M9 11.3h5'),
    'notebook-pen': tint('M8 4.5H7a3 3 0 0 0-3 3V17a3 3 0 0 0 3 3h1z') + line('M12.5 4.5H7a3 3 0 0 0-3 3V17a3 3 0 0 0 3 3h9.5a3 3 0 0 0 3-3v-5.5M8 4.5V20') + line('M12 14.2l.5-2.5 6.6-6.9a1.5 1.5 0 0 1 2.15 2.1l-6.7 6.9z'),
    'folder': both(FOLDER),
    'folder-plus': both(FOLDER) + line('M12 10.7v5.6M9.2 13.5h5.6'),
    'folder-open': line('M3.5 16.8V7.5A2.5 2.5 0 0 1 6 5h2.7a2.5 2.5 0 0 1 1.8.8l1.4 1.5h4.6A2.5 2.5 0 0 1 19 9.8v.7') + both('M3.6 17.2l1.7-4.9a2.6 2.6 0 0 1 2.5-1.8h12.1a1.4 1.4 0 0 1 1.33 1.83l-1.7 5.3a2.6 2.6 0 0 1-2.5 1.87H5.6a2.1 2.1 0 0 1-2-2.3z'),
    'hard-drive': both(box(3.5, 5.5, 17, 13)) + line('M3.5 13h17M15.7 15.8h1.1'),

    # ---------- sách, đọc ----------
    'book-open': tint(SPREAD_L) + line(SPREAD_L) + line(SPREAD_R),
    'book-open-check': tint(SPREAD_L) + line(SPREAD_L) + line('M12 7.2C13.6 5.6 16 5 19 5a1.5 1.5 0 0 1 1.5 1.5V10') + line('m14.5 16.2 2.4 2.4 4.6-4.9'),
    'book-a': BOOK + line('m11.3 15.3 2.7-6.6 2.7 6.6M12.2 13.2h3.6'),
    'bookmark': both('M8.5 3.5h7a2.5 2.5 0 0 1 2.5 2.5v13.3a.9.9 0 0 1-1.42.73L12 16.8l-4.58 3.23A.9.9 0 0 1 6 19.3V6a2.5 2.5 0 0 1 2.5-2.5z'),
    'flag': tint('M6 5.3c3.5-1.9 5.5 1.3 9 .5 1.1-.2 2-.6 3.5-1.2v9.2c-3.2 1.5-4.5 1.3-6.5.7-2.2-.7-3.8-.7-6 .2z') + line('M6 20.5V4.8M6 5.3c3.5-1.9 5.5 1.3 9 .5 1.1-.2 2-.6 3.5-1.2v9.2c-3.2 1.5-4.5 1.3-6.5.7-2.2-.7-3.8-.7-6 .2'),
    'gauge': tint('M5.4 17.7a8.5 8.5 0 1 1 13.2 0z') + line('M5.4 17.7a8.5 8.5 0 1 1 13.2 0M12 13.8l3.6-4.6') + dot(12, 13.8, 1.5),
    'hand': both('M8 13V7.2a1.6 1.6 0 0 1 3.2 0v-1.7a1.6 1.6 0 0 1 3.2 0v1.3a1.6 1.6 0 0 1 3.2 0v2.3a1.45 1.45 0 0 1 2.9 0V14a6.5 6.5 0 0 1-6.5 6.5h-1.1a6.5 6.5 0 0 1-5-2.35L4.1 13.5a1.55 1.55 0 0 1 2.3-2.1z') + line('M11.2 7v4.3M14.4 6.8v4.5M17.6 9v2.8'),
    'zoom-in': disc(10.8, 10.8, 7) + line('m16 16 4.5 4.5M10.8 8v5.6M8 10.8h5.6'),
    'zoom-out': disc(10.8, 10.8, 7) + line('m16 16 4.5 4.5M8 10.8h5.6'),
    'move-horizontal': line('M3.5 12h17M7.5 8l-4 4 4 4M16.5 8l4 4-4 4'),
    'maximize-2': line('M14 4h6v6M20 4l-6.5 6.5M10 20H4v-6M4 20l6.5-6.5'),
    'minimize-2': line('M20 10h-6V4M14 10l6.5-6.5M4 14h6v6M10 14l-6.5 6.5'),
    'mouse-pointer-2': both('M5.1 6.5a1.1 1.1 0 0 1 1.4-1.4l13 4.9a1.1 1.1 0 0 1 0 2.05L14 14l-1.95 5.5a1.1 1.1 0 0 1-2.05 0z'),
    'grip-vertical': ''.join(dot(x, y) for x in (9, 15) for y in (6, 12, 18)),
    'crop': line('M7.5 3v10.5a3 3 0 0 0 3 3H21M3 7.5h10.5a3 3 0 0 1 3 3V21'),

    # ---------- tìm, nhận dạng chữ ----------
    'search': disc(10.8, 10.8, 7) + line('m16 16 4.5 4.5'),
    'scan-search': CORNERS + disc(11.3, 11.3, 3.8) + line('m14.2 14.2 2.6 2.6'),
    'scan-text': CORNERS + line('M8 9h8M8 12h8M8 15h4.5'),
    'list-filter': line('M4 7h16M7 12h10M10 17h4'),
    'arrow-up-down': line('M8 5v14M4.5 8.5 8 5l3.5 3.5M16 19V5M12.5 15.5 16 19l3.5-3.5'),
    'case-sensitive': line('m3 17.5 4.2-11 4.2 11M4.5 13.7h5.4') + disc(17, 14.2, 3.3) + line('M20.3 10.9v6.6'),
    'languages': line('M3.5 6.5h9.5M8.3 4v2.5M11.3 6.5C10.3 10.5 8 13 4.5 14.5M5.8 9.5c1.2 2.2 2.7 3.6 4.7 4.5') + line('m12.5 20.5 4-9.5 4 9.5M13.9 17.3h5.2'),

    # ---------- ghi chú ----------
    'pen-line': both(PEN) + line('M13.5 20h6.5'),
    'pencil-line': both(PEN) + line('m13.3 7.5 3.2 3.2M13.5 20h6.5'),
    'highlighter': both('M9 10.7l5.6-6a2 2 0 0 1 2.9-.05l2 2a2 2 0 0 1 0 2.85L13.6 15.2z') + line('M9 10.7l-1.3 3.7 2.2 2.2 3.7-1.4M4 20.3h16'),
    'text-quote': tint('M5 5.5h13.5a1.5 1.5 0 0 1 1.5 1.5v10a1.5 1.5 0 0 1-1.5 1.5H5z') + line('M5 4.5v15M9.5 9.5h6.5M9.5 14h4'),
    'quote': both('M5.7 7h2.9a1.6 1.6 0 0 1 1.6 1.6v3H5.7a1.6 1.6 0 0 1-1.6-1.6V8.6A1.6 1.6 0 0 1 5.7 7z') + line('M10.2 11.5c0 2.9-1.3 4.7-3.9 5.5') + both('M15.4 7h2.9a1.6 1.6 0 0 1 1.6 1.6v3h-4.5a1.6 1.6 0 0 1-1.6-1.6V8.6A1.6 1.6 0 0 1 15.4 7z') + line('M19.9 11.5c0 2.9-1.3 4.7-3.9 5.5'),
    'bold': line('M7 4.5h5.8a3.7 3.7 0 0 1 0 7.4H7zM7 11.9h6.7a3.8 3.8 0 0 1 0 7.6H7z'),
    'italic': line('M10.5 4.5H18M6 19.5h7.5M14.3 4.5l-4.6 15'),
    'strikethrough': line('M16.7 7.5c-.6-1.9-2.4-3-4.7-3-2.7 0-4.7 1.4-4.7 3.5 0 .5.1.9.3 1.3M7 16.3c.6 2 2.5 3.2 5 3.2 2.9 0 5-1.5 5-3.8 0-.2 0-.4-.1-.6M4 12h16'),
    'code': line('m8.5 7-5 5 5 5M15.5 7l5 5-5 5'),
    'sigma': line('M17.5 7.8V5h-11l6.3 7-6.3 7h11v-2.8'),
    'heading-1': HEAD + line('M15.8 11.3 18.5 9.7V18'),
    'heading-2': HEAD + line('M15.7 11.7c.2-1.3 1.1-2 2.3-2 1.3 0 2.2.8 2.2 2 0 2-2.7 3.1-4.5 6.3h4.7'),
    'heading-3': HEAD + line('M15.7 10.6c.5-.6 1.2-.9 2.1-.9 1.3 0 2.2.7 2.2 1.9s-1 1.9-2.3 1.9c1.5 0 2.6.8 2.6 2.2 0 1.4-1.1 2.3-2.6 2.3-.9 0-1.7-.3-2.3-1'),
    'type': line('M5 7.5V5h14v2.5M12 5v14M9.5 19h5'),
    'list': line('M9 6.5h11M9 12h11M9 17.5h11') + dot(4.7, 6.5) + dot(4.7, 12) + dot(4.7, 17.5),
    'list-ordered': line('M10.5 6.5H20M10.5 12H20M10.5 17.5H20M4 5.3l1.5-.8v5M3.9 15.3c.1-.9.7-1.3 1.4-1.3.8 0 1.4.5 1.4 1.3 0 1.2-1.7 1.9-2.8 3.7h2.9'),
    'list-checks': line('M12.5 7.2H20M12.5 16.8H20M4 7.4l1.9 1.9 3.4-3.7M4 17l1.9 1.9 3.4-3.7'),
    'square': line(box(4, 4, 16, 16, 3.5)),
    'square-check': both(box(4, 4, 16, 16, 3.5)) + line('m8 12.3 2.8 2.8 5.2-5.6'),
    'table': tint('M3.5 9.7V7.5a3 3 0 0 1 3-3h11a3 3 0 0 1 3 3v2.2z') + line(FRAME) + line('M3.5 9.7h17M12 9.7v9.8'),
    'image': both(FRAME) + disc(8.7, 9.5, 1.5) + line('m4 17 4.3-3.7 3.6 3 3.7-4.3 4.7 4.5'),
    'link-2': line('M9.5 7.5H8a4.5 4.5 0 0 0 0 9h1.5M14.5 7.5H16a4.5 4.5 0 0 1 0 9h-1.5M8.8 12h6.4'),
    'replace': line('M4 8.5h13M13.5 5 17 8.5 13.5 12M20 15.5H7M10.5 12 7 15.5l3.5 3.5'),
    'save': both('M6.5 4H15l5 5v8.5a2.5 2.5 0 0 1-2.5 2.5h-11A2.5 2.5 0 0 1 4 17.5v-11A2.5 2.5 0 0 1 6.5 4z') + line('M8 20v-5.5h8V20M8.5 4v4.5h5'),

    # ---------- AI ----------
    'messages-square': both('M6 3.5h7.5A2.5 2.5 0 0 1 16 6v4.5a2.5 2.5 0 0 1-2.5 2.5H10l-3.3 2.8V13H6a2.5 2.5 0 0 1-2.5-2.5V6A2.5 2.5 0 0 1 6 3.5z') + line('M19 9.2a2.5 2.5 0 0 1 1.5 2.3V16a2.5 2.5 0 0 1-2.5 2.5h-.7v2.7L14 18.5h-2.5a2.5 2.5 0 0 1-1.8-.8'),
    'message-square-check': BUBBLE + line('m8.3 10.9 2.6 2.6 4.9-5.2'),
    'lightbulb': both('M9 16.8c0-1.5-.7-2.4-1.5-3.3a6 6 0 1 1 9 0c-.8.9-1.5 1.8-1.5 3.3z') + line('M10 20.5h4'),
    'cpu': line('M9.5 3.5v3M14.5 3.5v3M9.5 17.5v3M14.5 17.5v3M3.5 9.5h3M3.5 14.5h3M17.5 9.5h3M17.5 14.5h3') + both(box(6.5, 6.5, 11, 11, 2.5)),
    'memory-stick': both(box(3.5, 6, 17, 9.5, 2.5)) + line('M7.5 9.5v2.5M12 9.5v2.5M16.5 9.5v2.5M7 15.5v2.5M12 15.5v2.5M17 15.5v2.5'),
    'bot-off': tint('M9.5 8H17a3 3 0 0 1 3 3v6.5z') + line('M12.5 8H17a3 3 0 0 1 3 3v5M16.5 19.5H7a3 3 0 0 1-3-3V11a3 3 0 0 1 3-3h.7M12 8V4.5M4 4l16 16M9 12.7v1.6'),
    'headphones': line('M4.5 14.5V12a7.5 7.5 0 0 1 15 0v2.5') + both(box(3.5, 13.5, 4.5, 7, 2)) + both(box(16, 13.5, 4.5, 7, 2)),
    'ear': line('M6.5 10a5.5 5.5 0 0 1 11 0c0 3.8-3.7 4.3-3.7 7.3a3.2 3.2 0 0 1-6 1.5M10 10a2 2 0 0 1 4 0c0 1.7-1.9 1.9-1.9 3.7'),

    # ---------- trạng thái ----------
    'check': line('m5 12.8 4.5 4.5L19 7.2'),
    'x': line('m6.5 6.5 11 11M17.5 6.5l-11 11'),
    'plus': line('M12 5.5v13M5.5 12h13'),
    'minus': line('M5.5 12h13'),
    'equal': line('M5.5 9h13M5.5 15h13'),
    'ellipsis': dot(5.5, 12, 1.6) + dot(12, 12, 1.6) + dot(18.5, 12, 1.6),
    'circle': disc(12, 12, 8.5),
    'circle-dashed': '<circle cx="12" cy="12" r="8.5" stroke-dasharray="3.2 3.476"/>',
    'circle-check': RING + line('m8.2 12.3 2.7 2.7 5-5.4'),
    'circle-minus': RING + line('M8.5 12h7'),
    'circle-plus': RING + line('M12 8.5v7M8.5 12h7'),
    'circle-slash': RING + line('m6.2 6.2 11.6 11.6'),
    'circle-alert': RING + line('M12 7.8v4.8') + dot(12, 16),
    'circle-help': RING + QUESTION,
    'badge-help': both(box(3.5, 3.5, 17, 17, 5.5)) + QUESTION,
    'info': RING + line('M12 11.4v4.8') + dot(12, 8),
    'triangle-alert': both('M10 4.9a2.3 2.3 0 0 1 4 0l6.4 11.5a2.3 2.3 0 0 1-2 3.4H5.6a2.3 2.3 0 0 1-2-3.4z') + line('M12 9.3v4') + dot(12, 16.5),
    'loader-circle': line('M20.5 12a8.5 8.5 0 1 1-5.9-8.09'),
    'lock': line('M8 10.5V8a4 4 0 0 1 8 0v2.5') + both(box(5, 10.5, 14, 10)) + line('M12 14.5v2'),
    'cloud-off': line('M4 4l16 16M9.9 6.2a5.3 5.3 0 0 1 7.2 4.4 3.9 3.9 0 0 1 2.7 6M6.8 8.9a5 5 0 0 0-.3 1.7 4 4 0 0 0 .5 7.9h9.4'),
    'wifi-off': line('M4 4l16 16M2.1 9.1a14 14 0 0 1 2.8-2.2M8.7 5.4a14 14 0 0 1 13.2 3.7M5.3 12.3a9.5 9.5 0 0 1 2.9-2M12.8 9.5a9.5 9.5 0 0 1 5.9 2.8M8.5 15.5a5 5 0 0 1 4.7-1.35') + dot(12, 19.2, 1.5),
    'eye': both('M3.3 12.9a2 2 0 0 1 0-1.8C5.2 7.6 8.3 5.7 12 5.7s6.8 1.9 8.7 5.4a2 2 0 0 1 0 1.8c-1.9 3.5-5 5.4-8.7 5.4s-6.8-1.9-8.7-5.4z') + disc(12, 12, 2.7),

    # ---------- lệnh ----------
    'trash-2': tint('M6.3 7h11.4l-.75 11a2.7 2.7 0 0 1-2.7 2.5h-4.5A2.7 2.7 0 0 1 7.05 18z') + line('M4.5 7h15M9 7V5.5a2 2 0 0 1 2-2h2a2 2 0 0 1 2 2V7M6.3 7l.75 11a2.7 2.7 0 0 0 2.7 2.5h4.5a2.7 2.7 0 0 0 2.7-2.5L17.7 7M12 11v5.5'),
    'eraser': tint('M9 8.5l6.7 6.7-3.9 3.9H8.2l-3.5-3.5a2.1 2.1 0 0 1 0-3z') + line('M12.8 4.7a2.1 2.1 0 0 1 3 0l3.7 3.7a2.1 2.1 0 0 1 0 3l-8 8H8.5l-3.8-3.8a2.1 2.1 0 0 1 0-3zM9 8.5l6.7 6.7M15 19.5h5'),
    'copy': both(box(8.5, 8.5, 12, 12)) + line('M5.5 15.5a2 2 0 0 1-2-2v-7a3 3 0 0 1 3-3h7a2 2 0 0 1 2 2'),
    'terminal': both(FRAME) + line('m7.5 9 3 3-3 3M12.8 15h3.7'),
    'download': line('M12 3.5v11.5M7.5 10.5 12 15l4.5-4.5') + TRAY,
    'upload': line('M12 15V3.5M7.5 8 12 3.5 16.5 8') + TRAY,
    'external-link': line('M14 4h6v6M20 4l-8.5 8.5M10 5H7a3 3 0 0 0-3 3v9a3 3 0 0 0 3 3h9a3 3 0 0 0 3-3v-3'),
    'send-horizontal': both('M4.3 5.9c-.4-1 .6-2 1.6-1.5l13.8 6.6a1.1 1.1 0 0 1 0 2L5.9 19.6c-1 .5-2-.5-1.6-1.5L6.7 12z') + line('M6.7 12h6'),
    'play': both('M7.5 6.3v11.4a1.5 1.5 0 0 0 2.3 1.26l8.9-5.7a1.5 1.5 0 0 0 0-2.52l-8.9-5.7A1.5 1.5 0 0 0 7.5 6.3z'),
    'step-forward': both('M6.5 7v10a1.4 1.4 0 0 0 2.15 1.18l7.7-5a1.4 1.4 0 0 0 0-2.36l-7.7-5A1.4 1.4 0 0 0 6.5 7z') + line('M19.5 6v12'),
    'step-back': both('M17.5 7v10a1.4 1.4 0 0 1-2.15 1.18l-7.7-5a1.4 1.4 0 0 1 0-2.36l7.7-5A1.4 1.4 0 0 1 17.5 7z') + line('M4.5 6v12'),
    'pause': both(box(6, 5, 4.2, 14, 1.4)) + both(box(13.8, 5, 4.2, 14, 1.4)),
    'power': line('M12 3.5v8M7.3 6.3a8 8 0 1 0 9.4 0'),
    'rotate-cw': line('M20 4.5v5h-5M19.6 9.5a8.3 8.3 0 1 0 .5 4.2'),
    'rotate-ccw': line('M4 4.5v5h5M4.4 9.5a8.3 8.3 0 1 1-.5 4.2'),
    'history': line('M4 4.5v5h5M4.4 9.5a8.3 8.3 0 1 1-.5 4.2M12 8v4.5l3 1.8'),
    'undo-2': line('M8.5 5 4 9.5 8.5 14M4 9.5h10.7a5 5 0 0 1 0 10H11'),
    'clock': RING + line('M12 7.3V12l3.2 1.9'),
    'calendar': tint('M3.5 9.7V8a3 3 0 0 1 3-3h11a3 3 0 0 1 3 3v1.7z') + line(box(3.5, 5, 17, 15.5)) + line('M3.5 9.7h17M8 3v3.5M16 3v3.5'),
    'layers': both('M10.9 4.4a2.4 2.4 0 0 1 2.2 0l6.8 3.5a.9.9 0 0 1 0 1.6l-6.8 3.5a2.4 2.4 0 0 1-2.2 0L4.1 9.5a.9.9 0 0 1 0-1.6z') + line('m3.8 13.7 7.1 3.7a2.4 2.4 0 0 0 2.2 0l7.1-3.7'),
    'keyboard': both(box(3, 6, 18, 12)) + dot(7.5, 10, 1.1) + dot(12, 10, 1.1) + dot(16.5, 10, 1.1) + line('M8.5 14.3h7'),
    'command': line('M9 9V6.3A2.7 2.7 0 1 0 6.3 9h11.4A2.7 2.7 0 1 0 15 6.3v11.4a2.7 2.7 0 1 0 2.7-2.7H6.3A2.7 2.7 0 1 0 9 17.7z'),
    'corner-down-left': line('M19.5 5v6a4 4 0 0 1-4 4h-11M9 10.5 4.5 15 9 19.5'),

    # ---------- giao diện ----------
    'palette': both('M12 3.5a8.5 8.5 0 0 0 0 17c1.5 0 2.2-.9 2.2-1.9 0-1.2-.9-1.7-.9-2.8s.9-1.8 2-1.8h1.9a3.3 3.3 0 0 0 3.3-3.4c0-4-3.8-7.1-8.5-7.1z') + dot(7.9, 11.5, 1.2) + dot(10.7, 7.9, 1.2) + dot(15.2, 8.3, 1.2),
    'paintbrush': both('M4.5 19.7c1.6-1 1.3-2.5 1.7-3.9a3.2 3.2 0 1 1 5.6 2.9c-1.5 1.7-5 1.9-7.3 1z') + line('M9.7 12.8l7.8-8.2a1.9 1.9 0 0 1 2.7 2.7l-8.2 7.8'),
    'sun': disc_tint(12, 12, 3.9) + line('M12 3v1.8M12 19.2V21M3 12h1.8M19.2 12H21M5.64 5.64l1.27 1.27M17.09 17.09l1.27 1.27M5.64 18.36l1.27-1.27M17.09 6.91l1.27-1.27'),
    'moon': both('M20 14.3A8.3 8.3 0 1 1 9.7 4a6.6 6.6 0 0 0 10.3 10.3z'),
    'monitor': both(box(3.5, 4.5, 17, 12)) + line('M12 16.5v4M8.5 20.5h7'),
    'contrast': '<path d="M12 3.5a8.5 8.5 0 0 1 0 17z" fill="currentColor" stroke="none"/>' + disc(12, 12, 8.5),
    'tree-rings': both('M12.6 3.5c4.6.1 7.9 3.6 7.9 8.3 0 5-3.6 8.7-8.5 8.7s-8.5-3.5-8.5-8.3c0-5 3.9-8.8 9.1-8.7z') + line('M12.4 7.2c2.6.1 4.3 2 4.3 4.6 0 2.8-2 4.9-4.8 4.9S7.2 14.8 7.2 12.1c0-2.9 2.2-5 5.2-4.9z') + dot(11.8, 12, 1.4),

    # ---------- mũi tên ----------
    'arrow-right': line('M4.5 12h15M13.5 6l6 6-6 6'),
    'arrow-left': line('M19.5 12h-15M10.5 6l-6 6 6 6'),
    'arrow-up': line('M12 19.5v-15M6 10.5l6-6 6 6'),
    'arrow-down': line('M12 4.5v15M6 13.5l6 6 6-6'),
    'arrow-up-right': line('M6.5 17.5l11-11M9 6.5h8.5V15'),
    'chevron-right': line('m9.5 7 5 5-5 5'),
    'chevron-left': line('m14.5 7-5 5 5 5'),
    'chevron-down': line('m7 9.5 5 5 5-5'),
}


def svg(name):
    return ('<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" '
            f'stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">{ICONS[name]}</svg>\n')


if __name__ == '__main__':
    os.makedirs(OUT, exist_ok=True)
    for f in os.listdir(OUT):
        if f.endswith('.svg') and f[:-4] not in ICONS:
            os.remove(os.path.join(OUT, f))
    for name in ICONS:
        with open(os.path.join(OUT, name + '.svg'), 'w', encoding='utf-8', newline='\n') as f:
            f.write(svg(name))
    print(len(ICONS), 'icon')
