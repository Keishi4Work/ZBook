"""Zbook UI kit: sinh markup dùng class trong canvas/project/shared/zbook.css.
Mọi hàm trả về chuỗi HTML tĩnh. Dùng:
    from zb import *
    write('search/Results', 'Kết quả tìm kiếm', 1440, 900, app(...), theme='light')
"""
import os, re, json, html
ROOT = os.path.dirname(os.path.abspath(__file__))
PROJECT = os.path.join(ROOT, 'canvas', 'project')
FONTS = 'https://fonts.googleapis.com/css2?family=Inter:ital,wght@0,400;0,500;0,600;1,400;1,500&family=JetBrains+Mono:wght@400;500&family=Source+Serif+4:ital,wght@0,400;0,600;1,400;1,600&display=swap'

def esc(s): return html.escape(s, quote=True)

def icon(name, size=16, cls='', style='', label=None):
    raw = open(os.path.join(ROOT, 'icons', name + '.svg'), encoding='utf-8').read()
    inner = re.search(r'<svg[^>]*>(.*)</svg>', raw, re.S).group(1)
    inner = re.sub(r'<metadata>.*?</metadata>', '', inner, flags=re.S)  # bỏ khối nguồn gốc C2PA, nặng 8 KB mỗi icon
    inner = re.sub(r'\s+', ' ', inner).strip()
    inner = re.sub(r'<(\w+)([^>]*?)\s*/>', r'<\1\2></\1>', inner)
    a11y = f'role="img" aria-label="{esc(label)}"' if label else 'aria-hidden="true"'
    c = f' class="{cls}"' if cls else ''
    s = f' style="{style}"' if style else ''
    return (f'<svg{c}{s} width="{size}" height="{size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" '
            f'stroke-width="{1.5*24/size if size<20 else 1.5:g}" stroke-linecap="round" stroke-linejoin="round" {a11y}>{inner}</svg>')

KIND = {'pdf': ('file-text', 'k-pdf'), 'note': ('notebook-pen', 'k-note')}
def kind_icon(k, size=16): return icon(KIND[k][0], size, KIND[k][1])

# ---------- control ----------
def btn(label, kind='', ic=None, kbd_=None, state='', style='', disabled=False):
    k = f'<span style="opacity:.75;font-weight:400;font-size:11px">{kbd_}</span>' if kbd_ else ''
    return (f'<button class="z-btn {kind} {state}"{" disabled" if disabled else ""}{f" style={chr(34)}{style}{chr(34)}" if style else ""}>'
            f'{icon(ic) if ic else ""}{label}{k}</button>')
def ibtn(ic, label, state='', sm=False, size=16, disabled=False):
    return f'<button class="z-ibtn {"sm" if sm else ""} {state}" aria-label="{esc(label)}" title="{esc(label)}"{" disabled" if disabled else ""}>{icon(ic, size)}</button>'
def kbd(*keys): return '<span style="display:inline-flex;gap:3px">' + ''.join(f'<span class="z-kbd">{k}</span>' for k in keys) + '</span>'
def field(value='', placeholder='', ic='search', right='', state='', label=None, quiet=False):
    lab = esc(label or placeholder or value)
    return (f'<label class="z-field {"quiet" if quiet else ""} {state}">{icon(ic) if ic else ""}'
            f'<input aria-label="{lab}" placeholder="{esc(placeholder)}" value="{esc(value)}">{right}</label>')
def seg(items, on=0): return '<div class="z-seg">' + ''.join(f'<button class="{"is-on" if i==on else ""}">{t}</button>' for i, t in enumerate(items)) + '</div>'
def check(on=False): return f'<span class="z-check {"is-on" if on else ""}">{icon("check",12) if on else ""}</span>'
def switch(on, label): return f'<button class="z-switch {"is-on" if on else ""}" role="switch" aria-checked="{"true" if on else "false"}" aria-label="{esc(label)}"></button>'
def chip(text, kind='pdf', broken=False):
    return f'<button class="z-chip {"note" if kind=="note" else ""} {"is-broken" if broken else ""}">{icon(KIND[kind][0],12)}{text}</button>'
def tag(text, tone='', ic=None): return f'<span class="z-tag {tone}">{icon(ic,12) if ic else ""}{text}</span>'
def progress(read, style=''): return f'<span class="z-prog" style="{style}"><i style="width:{read:.4g}%"></i></span>'
def ring(pct, size=14):
    r = size/2 - 1.5; c = 2*3.14159*r
    return (f'<svg width="{size}" height="{size}" viewBox="0 0 {size} {size}" aria-hidden="true" style="transform:rotate(-90deg)">'
            f'<circle cx="{size/2}" cy="{size/2}" r="{r}" fill="none" stroke="currentColor" stroke-opacity=".2" stroke-width="2"></circle>'
            f'<circle cx="{size/2}" cy="{size/2}" r="{r}" fill="none" stroke="var(--accent)" stroke-width="2" stroke-dasharray="{c*pct/100:.2f} {c:.2f}"></circle></svg>')

# ---------- dữ liệu mẫu dùng chung: giữ nguyên ở mọi tab ----------
PROJECT_NAME = 'Xác suất'
PDFS = [  # tên, số trang, trang đã đọc, số đoạn đã diễn đạt
    ('Giáo trình Xác suất', 420, 168, 14), ('Bài giảng tuần 5', 38, 38, 6), ('Probability notes', 212, 47, 2),
    ('Bài tập có lời giải', 156, 23, 0), ('Đề thi các năm (scan)', 340, 0, 0), ('Thống kê nhập môn', 288, 0, 0)]
NOTES = ['Kỳ vọng có điều kiện', 'Các phân phối hay gặp', 'Luật số lớn', 'Câu hỏi chưa rõ']
TOTAL = sum(p[1] for p in PDFS); READ = sum(p[2] for p in PDFS); EXPRESSED = sum(p[3] for p in PDFS)
def vn(n): return f'{n:,}'.replace(',', '.')

# ---------- sidebar ----------
def row(name, kind='pdf', meta='', state='', more=False, ident=''):
    right = f'<span class="meta">{meta}</span>' if meta else ''
    if more: right = ibtn('ellipsis', f'Thao tác với {name}', sm=True)
    return f'<button class="z-row {state}"{ident}>{kind_icon(kind)}<span class="name ell">{name}</span>{right}</button>' if not more else \
           f'<div class="z-row {state}" style="padding-right:2px">{kind_icon(kind)}<span class="name ell">{name}</span>{right}</div>'
def pdf_meta(p, ocr=None):
    if ocr and p[0].startswith('Đề thi'): return f'<span style="display:inline-flex;align-items:center;gap:5px">{ring(ocr*100/p[1])}{ocr}/{p[1]}</span>'
    if not p[2]: return ''
    return f'{round(p[2]*100/p[1])}%'
def group(label, n, body, add, opened=True):
    return (f'<div><div class="z-group">{icon("chevron-down" if opened else "chevron-right",14)}<span>{label}</span><span class="n num">{n}</span>'
            f'<span style="flex:1"></span>{ibtn("plus", add, sm=True, size=14)}</div>'
            f'<div style="display:flex;flex-direction:column;gap:1px;padding:0 6px">{body if opened else ""}</div></div>')
def sidebar(selected=None, opened=(), ocr=128, states=None, width=256, search='', body=None, foot=None, extra_style=''):
    """selected: file đang focus. opened: file đang mở ở pane. states: {tên: class}. body: thay phần 2 nhóm (vd kết quả tìm kiếm)."""
    states = states or {}
    def st(n): return ' '.join(filter(None, ['is-selected' if n == selected else '', 'is-open' if n in opened else '', states.get(n, '')]))
    if body is None:
        pdfs = ''.join(row(p[0], 'pdf', pdf_meta(p, ocr), st(p[0])) for p in PDFS)
        notes = ''.join(row(n, 'note', '', st(n)) for n in NOTES)
        body = (f'<div style="display:flex;flex-direction:column;gap:6px;padding:4px 14px 10px"><div style="display:flex;justify-content:space-between" class="t-small ter num"><span>Đã đọc {vn(READ)}/{vn(TOTAL)} trang</span><span>{round(READ*100/TOTAL)}%</span></div>'
                f'{progress(READ*100/TOTAL)}</div>'
                f'<div style="display:flex;flex-direction:column;gap:12px">{group("PDF", len(PDFS), pdfs, "Thêm PDF")}{group("Ghi chú", len(NOTES), notes, "Ghi chú mới")}</div>')
    if foot is None:
        foot = (f'<span style="display:inline-flex;align-items:center;gap:6px">{ring(ocr*100/340)}Đang nhận dạng chữ</span>' if ocr else '<span>Sẵn sàng</span>')
    return (f'<nav class="z-side" aria-label="Tài liệu trong project" style="width:{width}px;{extra_style}">'
            f'<div style="padding:8px">{field(search, "Tìm trong project", quiet=True, right="" if search else "<span class=&quot;t-small ter&quot;>Ctrl Shift F</span>".replace("&quot;", chr(34)))}</div>'
            f'<div style="flex:1;min-height:0;overflow:hidden">{body}</div>'
            f'<div class="foot"><span style="flex:1">{foot}</span>{ibtn("settings", "Cài đặt", sm=True, size=14)}</div></nav>')

# ---------- khung ----------
def titlebar(project=PROJECT_NAME, split=False, side=True, omni=True):
    o = (f'<button class="z-field quiet" style="height:26px;justify-content:center;font-size:12px" aria-label="Tìm hoặc mở file">{icon("search",14)}<span class="ell">Tìm hoặc mở file</span><span class="t-small ter">Ctrl P</span></button>' if omni else '<span></span>')
    return (f'<header class="z-title"><div style="display:flex;align-items:center;gap:2px;min-width:0">'
            f'<button class="z-btn ghost" style="font-weight:600" aria-label="Đổi project">{icon("library",16,style="color:var(--accent)")}<span class="ell">{project}</span>{icon("chevron-down",14)}</button></div>'
            f'{o}<div class="right">{ibtn("panel-left","Ẩn hoặc hiện sidebar (Ctrl Shift B)", "is-on" if side else "")}{ibtn("columns-2","Chia hai pane (Ctrl \\)", "is-on" if split else "")}'
            f'<span style="width:8px"></span><button class="wc" aria-label="Thu nhỏ">{icon("minus",14)}</button><button class="wc" aria-label="Phóng to">{icon("square",12)}</button><button class="wc" aria-label="Đóng">{icon("x",16)}</button></div></header>')
def tab(name, kind='pdf', active=False, preview=False):
    return (f'<div class="z-tab {"is-active" if active else ""} {"is-preview" if preview else ""}">{kind_icon(kind,14)}<span class="ell">{name}</span>'
            f'<span class="x">{ibtn("x", f"Đóng {name}", sm=True, size=12)}</span></div>')
def stat_btn(ic, text, label='', on=False, pressed=False):
    """Nút chữ ở thanh dưới. Pane dưới 480 tự ẩn chữ (.lb), còn icon."""
    st = 'background:var(--accent-soft);color:var(--accent);' if on else 'background:var(--bg-pressed);color:var(--text-primary);' if pressed else ''
    return f'<button class="z-btn ghost" style="{st}height:24px;padding:0 6px;gap:5px;font:400 11px/16px var(--font-ui)" aria-label="{label or text}">{icon(ic,14)}<span class="lb">{text}</span></button>'
def read_btn(state='Đã đọc', on=False): return stat_btn({'Đã đọc':'book-open-check','Bỏ qua':'circle-minus'}.get(state,'book-open'), state, f'Trạng thái trang này: {state}', pressed=on)
def ask_btn(on=False): return stat_btn('messages-square', 'Hỏi', 'Hỏi (Ctrl J)', on)
def is_read(page, total): return not (total in (340, 288) or total == 420 and not (page <= 142 or 318 <= page <= 345))   # khớp dữ liệu mẫu của trang Tiến độ
def pdf_status(page=142, total=420, zoom=110, left='', name='', read=None, read_on=False, ask=True, ask_on=False):
    """Thứ tự cố định: Mục lục, Đã đọc, Hỏi, rồi left (trạng thái nhận dạng chữ). ask=False khi tắt AI."""
    if read is None: read = 'Đã đọc' if is_read(page, total) else 'Chưa đọc'
    return (f'<div class="z-status pdf"><div class="grp" style="margin-left:-6px">{ibtn("list","Mục lục",sm=True,size=14)}{read_btn(read, read_on) if read else ""}{ask_btn(ask_on) if ask else ""}{left}</div>'
            f'<div class="grp">{ibtn("chevron-left","Trang trước",sm=True,size=14)}<span>{page} / {total}</span>{ibtn("chevron-right","Trang sau",sm=True,size=14)}</div>'
            f'<div class="grp">{ibtn("zoom-out","Thu nhỏ",sm=True,size=14)}<span>{zoom}%</span>{ibtn("zoom-in","Phóng to",sm=True,size=14)}</div></div>')
def note_status(words=86, state='Đã lưu'):
    return f'<div class="z-status"><span>{state}</span><span style="padding-right:6px">{words} từ</span></div>'
def pane(tabs, content, status, focused=False, flex=1, overlay='', style=''):
    return (f'<section class="z-pane {"is-focused" if focused else ""}" style="flex:{flex} 1 0;{style}">'
            f'<div class="z-tabs">{tabs}</div><div class="z-content">{content}</div>{status}{overlay}</section>')
def divider(hover=False): return f'<div class="z-divider {"is-hover" if hover else ""}"></div>'
def app(side, panes, overlay='', title=None, split=None):
    """side: sidebar(...) hoặc '' khi ẩn. panes: list 1-2 pane. overlay: lớp nổi đặt absolute theo cửa sổ."""
    if len(panes) > 2: raise ValueError('Tối đa 2 pane')
    return (f'<div class="z-win">{title or titlebar(split=len(panes)==2 if split is None else split, side=bool(side))}'
            f'<div class="z-body">{side}<main class="z-panes">{divider().join(panes)}</main></div>{overlay}</div>')

# ---------- nội dung mẫu ----------
def frac(a, b): return f'<span style="display:inline-flex;flex-direction:column;align-items:center;vertical-align:middle;font-size:.72em;line-height:1.15"><span style="border-bottom:1px solid currentColor;padding:0 2px">{a}</span><span>{b}</span></span>'
def quote_mark(on=False, zoom=1):
    """NOTE-06: dấu ở lề, cùng dòng đầu của đoạn đã trích. Vùng bấm 24 px, không phóng theo zoom."""
    return f'<button class="z-qmark" aria-label="Mở chỗ đã trích trong ghi chú" title="Mở chỗ đã trích trong ghi chú" style="zoom:{1/zoom:.4g};left:{max(0, 44*zoom-24):.0f}px;{"box-shadow:0 0 0 2px var(--accent)" if on else ""}">{icon("quote",14)}</button>'
def paper_expectation(paper='original', hl=True, marks=None, width=612, tail=True, zoom=1, quoted=True):
    """Trang 142. marks thay từng đoạn: {'defn': html, 'rv': html, 'thm': html, 'ex': html}"""
    m = marks or {}
    rv = m.get('rv', ('<span class="hl">' if hl else '<span>') + 'kỳ vọng có điều kiện E[<i>X</i> | <i>Y</i>] là một biến ngẫu nhiên, nhận giá trị E[<i>X</i> | <i>Y</i> = <i>y</i>] khi <i>Y</i> = <i>y</i></span>')
    ex = m.get('ex', 'Xét kết quả lần tung đầu tiên, ta có')
    qm = f'<div style="height:0">{quote_mark(zoom=zoom)}</div>' if quoted and 'z-qmark' not in rv else ''   # ghi chú mẫu có trích câu này
    return (f'<article class="z-paper" data-paper="{paper}" style="width:{width}px;zoom:{zoom}"><div class="run"><span>Chương 4. Kỳ vọng</span><span>142</span></div>'
            f'<h2>4.3 Kỳ vọng có điều kiện</h2>'
            f'<p>{m.get("defn","Cho hai biến ngẫu nhiên rời rạc <i>X</i> và <i>Y</i>. Với mỗi giá trị <i>y</i> có P(<i>Y</i> = <i>y</i>) &gt; 0, kỳ vọng của <i>X</i> khi biết <i>Y</i> = <i>y</i> là")}</p>'
            f'<div class="eq"><span>E[<i>X</i> | <i>Y</i> = <i>y</i>] = ∑<sub style="font-size:.65em"><i>x</i></sub> <i>x</i> · P(<i>X</i> = <i>x</i> | <i>Y</i> = <i>y</i>)</span></div>'
            f'{qm}<p>Khi <i>y</i> thay đổi, giá trị này cũng thay đổi. Vì vậy, {rv}.</p>'
            f'<p>{m.get("thm","<strong>Định lý 4.5</strong> (Kỳ vọng toàn phần). <em>Nếu E|X| &lt; ∞ thì E[E[X | Y]] = E[X].</em>")}</p>'
            f'<p><strong>Ví dụ 4.6.</strong> Gieo một con xúc xắc cân đối. Gọi <i>X</i> là số chấm, <i>Y</i> = 1 nếu số chấm chẵn và <i>Y</i> = 0 nếu lẻ. Khi đó E[<i>X</i> | <i>Y</i> = 1] = 4 và E[<i>X</i> | <i>Y</i> = 0] = 3, nên E[<i>X</i>] = {frac(1,2)} · 4 + {frac(1,2)} · 3 = 3,5.</p>'
            + (f'<p><strong>Ví dụ 4.7.</strong> Tung một đồng xu cân đối cho tới khi ra mặt ngửa. Gọi <i>N</i> là số lần tung. {ex}</p>'
            f'<div class="eq"><span>E[<i>N</i>] = 1 + {frac(1,2)} · E[<i>N</i>],</span></div><p>suy ra E[<i>N</i>] = 2.</p>' if tail else '') + '</article>')
def paper_exercise(paper='original', width=612, zoom=1):
    return (f'<article class="z-paper" data-paper="{paper}" style="width:{width}px;zoom:{zoom}"><div class="run"><span>Bài tập có lời giải</span><span>23</span></div>'
            '<h2>Tuần 5. Kỳ vọng có điều kiện</h2>'
            '<p><strong>Bài 5.1.</strong> Gieo một con xúc xắc cân đối. Gọi <i>X</i> là số chấm và <i>Y</i> = 1 nếu <i>X</i> ≤ 2, ngược lại <i>Y</i> = 0. Tính E[<i>X</i> | <i>Y</i>].</p>'
            '<p><strong>Bài 5.2.</strong> Gieo xúc xắc cân đối cho tới khi ra mặt 6. Tính số lần gieo trung bình bằng cách xét kết quả lần gieo đầu tiên.</p>'
            '<p><strong>Bài 5.3.</strong> Một cửa hàng có số khách <i>N</i> trong ngày với E[<i>N</i>] = 50. Mỗi khách chi tiêu trung bình 200 nghìn đồng, độc lập với <i>N</i>. Tính doanh thu trung bình trong ngày.</p>'
            '<h2 style="margin-top:28px">Lời giải</h2><p><strong>5.1.</strong> Khi <i>Y</i> = 1, <i>X</i> nhận 1 hoặc 2 với xác suất bằng nhau nên E[<i>X</i> | <i>Y</i> = 1] = 1,5. Khi <i>Y</i> = 0, <i>X</i> nhận 3, 4, 5, 6 nên E[<i>X</i> | <i>Y</i> = 0] = 4,5.</p></article>')
def well(*papers, readmap=True, shift=0):
    rm = '<div class="z-readmap"><i style="top:4%;height:26%"></i><i style="top:32%;height:5%"></i></div>' if readmap else ''
    return f'<div class="z-well"><div style="display:flex;flex-direction:column;align-items:center;gap:12px;margin-top:{-shift}px">{"".join(papers)}</div>{rm}</div>'
def note_expectation(caret=True, extra=''):
    return ('<div class="z-note"><h1>Kỳ vọng có điều kiện</h1>'
            '<p>Ý chính: biết thêm <i class="v">Y</i> thì mình đoán <i class="v">X</i> sát hơn.</p>'
            '<blockquote>Kỳ vọng có điều kiện E[X | Y] là một biến ngẫu nhiên, nhận giá trị E[X | Y = y] khi Y = y. '
            f'{chip("Giáo trình Xác suất · 142")}</blockquote>'
            f'<p>Khi biết <i class="v">Y</i> thì mình tính trung bình <i class="v">X</i> trong nhóm đó. <i class="v">Y</i> chưa biết trước nên kết quả cũng thay đổi theo <i class="v">Y</i>.{"<span class=&quot;z-caret&quot;></span>".replace("&quot;", chr(34)) if caret else ""}</p>'
            f'{extra}<h2>Còn phải làm</h2><div style="display:flex;flex-direction:column;gap:4px">'
            f'<div style="display:flex;gap:10px;align-items:center">{check(True)}<span class="sec">Đọc lại ví dụ 4.6</span></div>'
            f'<div style="display:flex;gap:10px;align-items:center">{check()}<span>Làm bài 5.1 và 5.2</span></div></div></div>')

# ---------- thẻ AI ----------
VERDICT = {'match': ('equal', 'Khớp'), 'off': ('eye', 'Chưa khớp'), 'none': ('circle-help', 'Không có trong đoạn này'), 'miss': ('circle-dashed', 'Còn thiếu'), 'unsure': ('circle-help', 'Chưa chắc')}   # 01-pedagogy 3A
VERDICT['has'], VERDICT['look'] = VERDICT['match'], VERDICT['off']   # tên khóa cũ
def verdict(k, n=None): return f'<span class="z-verdict {k}">{icon(VERDICT[k][0])}{VERDICT[k][1]}{f" {n}" if n else ""}</span>'
def steps(on, total=3): return f'<span class="z-steps" role="img" aria-label="Lượt {on} trên {total}">' + ''.join(f'<i class="{"is-on" if i<on else ""}"></i>' for i in range(total)) + '</span>'
def ai_card(title, body, acts='', ic='messages-square', right='', width=360, style=''):
    """Thẻ AI neo cạnh đoạn. right: vd steps(1). acts: các btn()."""
    return (f'<section class="z-float z-ai" aria-label="{title}" style="width:{width}px;{style}"><div class="head">{icon(ic,16,style="color:var(--accent)")}<span>{title}</span><span style="flex:1"></span>{right}'
            f'{ibtn("minus","Thu thành chấm ở lề (Esc)",sm=True,size=14)}</div><div class="body">{body}</div>{f"<div class={chr(34)}acts{chr(34)}>{acts}</div>" if acts else ""}</section>')
def bracket(top, height, left): return f'<span class="z-bracket" style="top:{top}px;height:{height}px;left:{left}px"></span>'
def selbar(style='', compact=False):
    """PDF-07: đúng 6 thao tác. compact=True khi pane hẹp hơn 480: chỉ còn icon, có tooltip."""
    items = [('quote','Trích'),('book-a','Giải nghĩa'),('messages-square','Hỏi'),('message-square-check','Kiểm tra ý hiểu')]
    mid = ''.join(ibtn(i, t) if compact else btn(t, 'ghost', i) for i, t in items)
    return (f'<div class="z-float z-selbar" role="toolbar" aria-label="Thao tác với đoạn chọn" style="{style}"><button class="z-ibtn" aria-label="Highlight vàng" style="position:relative">{icon("highlighter")}<i style="position:absolute;left:6px;right:6px;bottom:3px;height:3px;border-radius:2px;background:var(--hl-yellow)"></i></button>'
            f'{mid}<span class="sep"></span>{ibtn("copy","Copy (Ctrl C)")}</div>')
def hlbar(style=''):
    """Hiện khi nhấn vào highlight đã có: đổi màu, xóa."""
    sw = ''.join(f'<button class="z-swatch" aria-label="Đổi sang {n}"><i style="background:var(--hl-{c})"></i></button>' for c, n in [('yellow','vàng'),('green','xanh lá'),('blue','xanh dương'),('pink','hồng')])
    return f'<div class="z-float z-selbar" role="toolbar" aria-label="Sửa highlight" style="{style}">{sw}<span class="sep"></span>{ibtn("trash-2","Xóa highlight")}</div>'
def pane_msg(ic, title, text, acts='', tone='sec', extra='', w=380):
    """Pane không mở được tài liệu (mất file, mật khẩu, hỏng, chưa cắm ổ): giữa pane, nền chìm, nút chính bên phải."""
    c = {'sec':'var(--text-secondary)','bad':'var(--danger)','warn':'var(--warning)'}[tone]
    return (f'<div style="position:absolute;inset:0;display:grid;place-items:center;background:var(--bg-sunken)"><div style="width:{w}px;max-width:calc(100% - 48px);display:flex;flex-direction:column;align-items:center;gap:12px;text-align:center">'
            f'{icon(ic,24,style=f"color:{c}")}<div style="display:flex;flex-direction:column;gap:4px"><span class="t-title">{title}</span><span class="sec" style="text-wrap:pretty">{text}</span></div>{extra}<div style="display:flex;gap:8px;justify-content:center;margin-top:4px">{acts}</div></div></div>')
def ocr_low(): return tag('OCR mờ', 'warn', 'scan-text')
def scan_page(body, zoom=1, blur=.25, extra=''):
    """Trang quét: hơi nghiêng, mép xám. extra: nhãn góc trang, khung chọn."""
    return (f'<article class="z-paper" data-paper="original" style="zoom:{zoom};padding:0;overflow:hidden"><div style="position:absolute;inset:0;background:linear-gradient(90deg,color-mix(in srgb,var(--paper-text) 20%,var(--paper)),color-mix(in srgb,var(--paper-text) 5%,var(--paper)) 7%,color-mix(in srgb,var(--paper-text) 4%,var(--paper)) 92%,color-mix(in srgb,var(--paper-text) 12%,var(--paper)))"></div>'
            f'<div style="position:relative;padding:62px 62px 52px 70px;transform:rotate(-.7deg);filter:blur({blur}px);opacity:.88">{body}</div>{extra}</article>')
def page_tag(html_, zoom=1): return f'<div style="position:absolute;top:14px;right:16px;font:400 13px/20px var(--font-ui);color:var(--text-primary);zoom:{1/zoom:.4f};display:flex;gap:6px;align-items:center">{html_}</div>'
def toast(text, action=''): return f'<div class="z-float z-toast" role="status">{icon("check",16,style="color:var(--success)")}<span>{text}</span>{btn(action,"ghost",style="color:var(--accent)") if action else ibtn("x","Đóng",sm=True,size=14)}</div>'
def banner(text, action='', tone='', ic='triangle-alert'): return f'<div class="z-banner {tone}">{icon(ic,16,style=f"color:var(--{dict(danger='danger',info='accent').get(tone,'warning')})")}<span style="flex:1">{text}</span>{btn(action,"ghost") if action else ""}</div>'
def ghost(name, kind='pdf', x=0, y=0): return f'<div class="z-ghost" style="left:{x}px;top:{y}px">{kind_icon(kind)}{name}</div>'
def pointer(x, y): return f'<svg class="z-hand" style="left:{x}px;top:{y}px" width="20" height="20" viewBox="0 0 20 20" aria-hidden="true"><path d="M3 2l13 9-6 1 3.5 6-2.5 1-3-6-4 4z" stroke="#1F2023" stroke-width="1.2" stroke-linejoin="round"></path></svg>'
def drop(label, left='0', width='100%', ic='book-open'): return f'<div class="z-drop" style="top:0;bottom:0;left:{left};width:{width}"><span>{icon(ic)}{label}</span></div>'

# ---------- xuất artboard ----------
def write(path, title, w, h, body, theme='light', bg=None, script='', helmet='', props=None, fluid=False):
    """Ghi canvas/project/<path>.dc.html, cập nhật src/.sizes.json để shot.py và register.py dùng."""
    up = '../' * path.count('/')
    pr = dict(props or {}); pr['$preview'] = {'width': w, 'height': h}
    size = 'width:100%;min-height:100vh' if fluid else f'width:{w}px;height:{h}px'
    doc = f'''<!doctype html>
<html lang="vi">
<head>
<meta charset="utf-8">
<title>{esc(title)}</title>
<script src="./support.js"></script>
<link rel="stylesheet" href="{up or './'}shared/zbook.css">
</head>
<body>
<x-dc>
<helmet>
<link rel="stylesheet" href="{FONTS.replace('&','&amp;')}">
<style>
body{{margin:0}}
{helmet}
</style>
</helmet>
<div class="z" data-theme="{theme}" style="{size};{f"background:{bg};" if bg else ""}overflow:hidden">{body}</div>
</x-dc>
<script type="text/x-dc" data-dc-script data-props='{esc(json.dumps(pr, ensure_ascii=False)).replace("&quot;", chr(34))}'>
{script or "class Component extends DCLogic { renderVals() { return {}; } }"}
</script>
</body>
</html>
'''
    out = os.path.join(PROJECT, path + '.dc.html'); os.makedirs(os.path.dirname(out), exist_ok=True)
    open(out, 'w', encoding='utf-8').write(doc)
    sizes = os.path.join(PROJECT, '..', 'sizes', path.replace('/', '__') + '.json'); os.makedirs(os.path.dirname(sizes), exist_ok=True)
    json.dump({'path': path + '.dc.html', 'title': title, 'w': w, 'h': h}, open(sizes, 'w'), ensure_ascii=False)
    return out

# ---------- bố cục canvas ----------
def layout(page, rows):
    """rows: [(tiêu đề hàng hoặc None, [path, …]), …]. Ghi canvas/entries/<page>.json; merge.py đưa vào canvas.json."""
    boards, notes, order, y = {}, {}, [], 0
    for i, (head, paths) in enumerate(rows):
        sz = [json.load(open(os.path.join(PROJECT, '..', 'sizes', p.replace('/', '__') + '.json'))) for p in paths]
        if head:
            y += 240 if i else 0
            w = sum(s['w'] for s in sz) + 80 * (len(sz) - 1)
            notes[f'{page}-r{i}'] = {'x': 0, 'y': y - 240, 'text': head, 'kind': 'title1', 'maxW': max(w, 1200), 'page': page}
        x = 0
        for s in sz:
            boards[s['path']] = {'x': x, 'y': y, 'w': s['w'], 'h': s['h'], 'title': s['title'], 'page': page}
            t = open(os.path.join(PROJECT, s['path']), encoding='utf-8').read()
            if 'onClick' in t or 'onPointer' in t or 'onChange' in t: boards[s['path']]['is_interactive'] = True
            if 'min-height:100vh' in t: boards[s['path']]['expand'] = 'fill'
            order.append(s['path']); x += s['w'] + 80
        y += max(s['h'] for s in sz) + 120
    e = os.path.join(PROJECT, '..', 'entries'); os.makedirs(e, exist_ok=True)
    json.dump({'page': page, 'boards': boards, 'notes': notes, 'order': order}, open(os.path.join(e, page + '.json'), 'w'), ensure_ascii=False, indent=1)
