import sys, os; sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from zb import *
GT, BG, PN, BT, DT, TK = [p[0] for p in PDFS]
KV, PP, LS, CH = NOTES
Q = chr(34)

# ---------- hàm cục bộ của tab Project ----------
def col(*x, gap=8, style=''): return f'<div style="display:flex;flex-direction:column;gap:{gap}px;{style}">{"".join(x)}</div>'
def line(*x, gap=8, style=''): return f'<div style="display:flex;align-items:center;gap:{gap}px;{style}">{"".join(x)}</div>'
def link(t): return f'<button style="color:var(--accent);font-weight:500">{t}</button>'
def mut(t, cls='sec', style=''): return f'<span class="{cls}" style="{style}">{t}</span>'
def main_area(html_): return f'<section class="z-pane is-focused"><div class="z-content">{html_}</div></section>'
def at(x, y, h, z=8, extra=''): return f'<div style="position:absolute;left:{x}px;top:{y}px;z-index:{z};{extra}">{h}</div>'
def scrim(op=1): return '<div style="position:absolute;inset:0;z-index:7;background:#00000038"></div>'
def modal(title, body, acts, w=460, top=None):
    pos = f'top:{top}px' if top else 'top:50%;margin-top:-180px'
    return scrim() + f'<div class="z-float z-dialog" role="dialog" aria-label="{esc(title)}" style="position:absolute;z-index:8;left:50%;{pos};width:{w}px;transform:translateX(-50%)"><div class="t-title">{title}</div>{body}<div class="acts">{acts}</div></div>'
def toast_at(t): return f'<div style="position:absolute;z-index:8;bottom:42px;left:calc(256px + (100% - 256px)/2);transform:translateX(-50%)">{t}</div>'
def item(ic, label, meta='', on=False, danger=False, sub=''):
    return f'<button class="item {"is-on" if on else ""}" style="{"color:var(--danger)" if danger else ""}">{icon(ic)}<span class="ell">{label}</span>{f"<span class={Q}meta{Q}>{meta}</span>" if meta else ""}</button>'
def menu(*items, w=240): return f'<div class="z-float z-menu" role="menu" style="width:{w}px">{"".join(items)}</div>'

# Dải trang đã đọc: vị trí thật của các trang đã đọc trong file, vạch đậm là chỗ dừng lần trước. Đơn vị %.
MAP = {GT: ([(0, 34), (41, 6)], 33.8), BG: ([(0, 100)], None), PN: ([(0, 14), (31, 8)], 22), BT: ([(0, 14.8)], 14.8), DT: ([], None), TK: ([], None)}
def readmap(name, style='', blank=False):
    segs, last = ([], None) if blank else MAP[name]
    return (f'<span style="position:relative;display:block;height:14px;{style}"><span style="position:absolute;left:0;right:0;top:5px;height:4px;border-radius:2px;overflow:hidden;background:color-mix(in srgb,var(--text-primary) 12%,transparent)">'
            + ''.join(f'<i style="position:absolute;top:0;bottom:0;left:{a}%;width:{w}%;background:var(--read)"></i>' for a, w in segs) + '</span>'
            + (f'<i style="position:absolute;top:0;left:calc({last}% - 1px);width:2px;height:14px;border-radius:1px;background:var(--accent)"></i>' if last is not None else '') + '</span>')

# Sidebar dựng riêng để có hàng thiếu file, đang chờ, đang kéo.
def srow(name, kind='pdf', meta='', state='', style=''):
    return (f'<button class="z-row {state}" style="{style}">{kind_icon(kind)}<span class="name ell">{name}</span>' + (f'<span class="meta" style="display:inline-flex;align-items:center;gap:5px">{meta}</span>' if meta else '') + '</button>')
def ocr(n, t): return f'{ring(n*100/t)}{n}/{t}'
MISSING = f'<span style="color:var(--warning);display:inline-flex">{icon("triangle-alert", 14, label="Không tìm thấy file")}</span><span style="color:var(--accent);font-weight:500">Tìm lại</span>'
def head(read=READ, total=TOTAL):
    if not total: return ''
    t = f'<span>Đã đọc {vn(read)}/{vn(total)} trang</span><span>{round(read*100/total)}%</span>' if read else f'<span>Chưa bắt đầu</span><span>{vn(total)} trang</span>'
    return col(f'<div style="display:flex;justify-content:space-between" class="t-small ter num">{t}</div>', progress(read*100/total), gap=6, style='padding:4px 14px 10px')
def sbody(pdfs, notes, npdf=None, nnote=None, top=None, open_=(True, True)):
    return (head() if top is None else top) + col(group('PDF', len(pdfs) if npdf is None else npdf, ''.join(pdfs), 'Thêm PDF', open_[0]), group('Ghi chú', len(notes) if nnote is None else nnote, ''.join(notes), 'Ghi chú mới', open_[1]), gap=12)
def pdf_rows(**over):
    """over: thay từng hàng theo khóa GT, BG, …; None để bỏ hàng."""
    keys = dict(GT=GT, BG=BG, PN=PN, BT=BT, DT=DT, TK=TK); out = []
    for k, n in keys.items():
        if k in over:
            if over[k] is not None: out.append(over[k])
        else: out.append(srow(n, 'pdf', pdf_meta(next(p for p in PDFS if p[0] == n), 128)))
    return out
def note_rows(sel=None): return [srow(n, 'note', '', 'is-selected' if n == sel else '') for n in NOTES]

# ---------- 1. Bắt đầu một chủ đề ----------
def bare_title(): return titlebar('Chọn project', side=False, omni=False)
def welcome(over=False):
    zone = (f'<div class="z-dropzone {"is-over" if over else ""}" style="height:220px;gap:12px">'
            + (f'{icon("folder-plus", 24, style="color:var(--accent)")}<span class="t-title">Thả để tạo project mới</span><span class="sec">6 PDF</span>' if over else
               f'{icon("upload", 24)}<span>Thả PDF vào đây để tạo project từ các file đó</span>') + '</div>')
    return main_area(f'<div style="height:100%;display:grid;place-items:center"><div style="width:560px;display:flex;flex-direction:column;gap:28px;margin-top:-40px">'
        f'<div><h1 style="margin:0 0 8px;font:600 26px/34px var(--font-ui);letter-spacing:-.01em">Mỗi chủ đề là một project</h1><p class="sec" style="margin:0;font-size:15px;line-height:24px;text-wrap:pretty">Gom PDF và ghi chú của một chủ đề vào một chỗ, tìm trong tất cả cùng lúc, rồi học tiếp đúng chỗ đang dở.</p></div>'
        f'{zone}{line(btn("Tạo project", "primary", "plus"), btn("Mở thư mục project có sẵn", "", "folder-open"))}'
        f'<div class="t-label ter" style="display:flex;align-items:center;gap:6px">{icon("hard-drive", 14)}Mọi thứ chạy trên máy này. PDF gốc không bị sửa hay sao chép.</div></div></div>')
write('library/Welcome', 'Chưa có project', 1440, 900, app('', [welcome()], title=bare_title()))
def stack_ghost(n, x, y, name=GT):
    return (f'<div class="z-ghost" style="left:{x+6}px;top:{y+6}px;width:196px;opacity:.7"></div>' + f'<div class="z-ghost" style="left:{x}px;top:{y}px;width:196px">{kind_icon("pdf")}<span class="ell">{name}</span><span style="margin-left:auto;min-width:20px;height:18px;padding:0 5px;border-radius:9px;background:var(--accent);color:var(--accent-on);font:600 11px/18px var(--font-ui);text-align:center">{n}</span></div>')
write('library/WelcomeDrop', '1. Kéo 6 PDF từ máy vào cửa sổ', 1200, 750, app('', [welcome(True)], stack_ghost(6, 700, 420) + pointer(690, 412), title=bare_title()))

def fl(name, sub): return f'<div style="display:flex;align-items:center;gap:8px;height:26px">{kind_icon("pdf")}<span class="ell" style="flex:1">{name}</span><span class="t-small ter num">{sub}</span></div>'
def namebox(note=''):
    lab = lambda t, h, hint='': col(f'<span class="t-label-on">{t}</span>', h, hint, gap=6)
    return modal('Tạo project từ 6 PDF',
        lab('Tên project', field('Xác suất', ic=None, state='is-focus', label='Tên project'), mut('Gợi ý theo tên thư mục chứa các file này.', 'ter t-label'))
        + lab('Nơi lưu ghi chú', line(f'<span style="color:var(--text-secondary)">{icon("folder")}</span>', f'<span class="ell" style="flex:1">Documents\\Zbook\\Xác suất</span>', btn('Đổi', 'ghost', style='color:var(--accent)'), style='height:32px'), note)
        + lab('PDF', col(*[fl(p[0], f'{p[1]} trang') for p in PDFS[:3]], '<div class="sec" style="height:26px;display:flex;align-items:center;padding-left:24px">và 3 file nữa</div>', gap=0), mut('Các file vẫn nằm ở chỗ cũ.', 'ter t-label')),
        btn('Hủy') + btn('Tạo project', 'primary', kbd_='Enter'), top=140)
write('library/NameProject', '2. Đặt tên project', 1200, 750, app('', [welcome()], namebox(), title=bare_title()))

def plan(rows_, w=(300, 1, 150)):
    return f'<div style="display:flex;flex-direction:column">{"".join(rows_)}</div>'
def pline(name, right, kind='pdf', act='', blank=False, state=''):
    n = next((p for p in PDFS if p[0] == name), None)
    mid = readmap(name, 'flex:1', blank) if kind == 'pdf' and not blank and MAP[name][0] else '<span style="flex:1"></span>'
    return (f'<button class="z-row {state}" style="height:36px;gap:12px;border-radius:6px">{kind_icon(kind)}<span class="ell" style="width:200px;flex:none">{name}</span>{mid}<span class="t-label sec num" style="width:{170 if kind=="pdf" else 120}px;text-align:right;flex:none;white-space:nowrap">{right}</span></button>')
def sect(t, body, right=''): return col(f'<div style="display:flex;align-items:center;height:28px;padding:0 10px"><span style="font:600 13px/20px var(--font-ui);flex:1">{t}</span>{right}</div>', body, gap=0)
def title_block(t, sub, right=''): return f'<div style="display:flex;align-items:flex-end;padding:0 10px"><div style="flex:1"><h1 style="margin:0;font:600 26px/34px var(--font-ui);letter-spacing:-.01em">{t}</h1><div class="sec num" style="margin-top:4px">{sub}</div></div>{right}</div>'
def page_col(*x, gap=28, top=56, w=800): return f'<div style="max-width:{w}px;margin:0 auto;padding:{top}px 32px 0;display:flex;flex-direction:column;gap:{gap}px;box-sizing:content-box">{"".join(x)}</div>'

new_side = sidebar(body=sbody(pdf_rows(GT=srow(GT), BG=srow(BG), PN=srow(PN), BT=srow(BT, meta=f'<span class="z-spin" style="display:inline-flex">{icon("loader-circle", 14)}</span>'), DT=srow(DT, meta=ocr(12, 340)), TK=srow(TK, meta='Đang chờ')), [f'<div style="padding:2px 4px">{btn("Ghi chú mới", "ghost", "plus", style="color:var(--text-secondary);font-weight:400")}</div>'], nnote=0, top=head(0, TOTAL)),
                    foot=f'<span style="display:inline-flex;align-items:center;gap:6px">{ring(4)}Đang nhận dạng chữ</span>')
started = page_col(title_block('Xác suất', '6 PDF, 1.454 trang. Chưa bắt đầu.', btn('Bắt đầu đọc', 'primary', 'book-open', 'Enter')),
    sect('PDF', plan([pline(GT, '420 trang', blank=True, state='is-hover'), pline(BG, '38 trang', blank=True), pline(PN, '212 trang', blank=True), pline(BT, 'Đang kiểm tra', blank=True), pline(DT, 'Nhận dạng chữ 12/340', blank=True), pline(TK, 'Đang chờ', blank=True)])),
    f'<div class="sec" style="display:flex;gap:10px;padding:0 10px;line-height:20px"><span style="color:var(--accent);padding-top:2px">{icon("scan-text")}</span><span style="max-width:560px;text-wrap:pretty">Bạn đọc được mọi file ngay bây giờ. {DT} là bản quét, trang nào nhận dạng chữ xong thì tìm được trang đó.</span></div>')
write('library/JustAdded', '3. File có ngay, việc nền chạy sau', 1200, 750, app(new_side, [main_area(started)]))

# ---------- 2. Quay lại học tiếp ----------
def mini(theme_paper):
    """Bản thu nhỏ của bố cục lần trước: nội dung thật, không phải ảnh minh họa."""
    bar = lambda n, k, on: f'<div style="height:30px;display:flex;align-items:center;gap:8px;padding:0 14px;background:var(--bg-chrome);border-bottom:1px solid var(--border-subtle);box-shadow:inset 0 3px 0 {"var(--accent)" if on else "var(--border-control)"};font-weight:500">{kind_icon(k,14)}{n}</div>'
    return (f'<div aria-hidden="true" style="width:416px;height:250px;flex:none;overflow:hidden;border-radius:8px 0 0 8px;position:relative"><div style="zoom:.4;width:1040px;height:625px;display:flex">'
            f'<div style="flex:55;overflow:hidden;background:var(--bg-sunken)">{bar(GT,"pdf",False)}<div style="display:flex;justify-content:center;padding-top:14px">{paper_expectation(theme_paper, zoom=.88)}</div></div><div style="width:2px;background:var(--border-subtle)"></div>'
            f'<div style="flex:45;overflow:hidden;background:var(--bg-surface)">{bar(KV,"note",True)}{note_expectation(caret=False)}</div></div></div>')
def resume(paper='original'):
    return (f'<div style="display:flex;border-radius:8px;box-shadow:0 0 0 1px var(--border-subtle);background:var(--bg-surface)">{mini(paper)}<div style="flex:1;display:flex;flex-direction:column;padding:20px;border-left:1px solid var(--border-subtle);min-width:0">'
            f'<div class="t-label sec">Lần trước, hôm qua 22:40</div><div style="font:600 17px/26px var(--font-ui);margin-top:6px;text-wrap:balance">4.3 Kỳ vọng có điều kiện</div>'
            f'<div style="display:flex;flex-direction:column;gap:6px;margin-top:10px"><span style="display:flex;gap:8px;align-items:center">{kind_icon("pdf")}<span class="ell">{GT}</span><span class="ter num" style="white-space:nowrap">tr. 142</span></span><span style="display:flex;gap:8px;align-items:center">{kind_icon("note")}<span class="ell">{KV}</span></span></div>'
            f'<span style="flex:1"></span>{btn("Đọc tiếp", "primary", "book-open", "Enter", style="height:36px;align-self:stretch")}</div></div>')
def home(paper='original'):
    done = f'<span style="color:var(--accent);font-weight:500">Đánh dấu đã xong</span>'
    return page_col(title_block('Xác suất', f'Đã đọc {vn(READ)}/{vn(TOTAL)} trang. {EXPRESSED} đoạn đã diễn đạt. {link("Xem tiến độ")}'), resume(paper),
        sect('PDF', plan([pline(GT, 'tr. 142 / 420'), pline(BG, f'<span class="ter">Đã đọc hết.</span> {done}'), pline(PN, 'tr. 47 / 212'), pline(BT, 'tr. 23 / 156'), pline(DT, 'Chưa bắt đầu, 340 trang'), pline(TK, 'Chưa bắt đầu, 288 trang')])),
        sect('Ghi chú mới sửa', plan([pline(KV, 'Hôm qua', 'note'), pline(CH, 'Hôm qua', 'note'), pline(PP, '20 tháng 12', 'note')])), gap=22, top=40)
write('library/Home', 'Mở app: đọc tiếp đúng chỗ lần trước', 1440, 900, app(sidebar(), [main_area(home())]))
write('library/HomeDark', 'Mở app, bản tối', 1440, 900, app(sidebar(), [main_area(home('dark'))]), theme='dark')

def proj(name, sub, pct=None, on=False, hover=False, missing=False):
    lead = icon('check', 16, style='color:var(--accent)') if on else '<span style="width:16px"></span>'
    r = ibtn('ellipsis', f'Thao tác với {name}', sm=True) if hover else (link('Tìm lại') if missing else (f'<span class="t-small ter num">{pct}</span>' if pct else ''))
    return (f'<div class="item {"is-on" if hover else ""}" role="menuitem" style="height:44px;gap:10px">{lead}<span style="flex:1;min-width:0;display:flex;flex-direction:column"><span class="ell" style="{"font-weight:600" if on else ""}{";color:var(--text-tertiary)" if missing else ""}">{name}</span>'
            f'<span class="t-small {"" if missing else "ter"}" style="{"color:var(--warning)" if missing else ""}">{sub}</span></span>{r}</div>')
pm = menu(proj('Xác suất', '6 PDF, 4 ghi chú', '19%', True), proj('Giải tích 1', 'Mở 3 ngày trước', '64%', hover=True), proj('Học máy', 'Mở 12 tháng 12', '8%'), proj('Tiếng Anh học thuật', 'Không tìm thấy thư mục', missing=True), '<hr>', item('house', 'Tổng quan của Xác suất'), item('plus', 'Tạo project'), item('folder-open', 'Mở thư mục project có sẵn'), w=320)
sub = menu(item('pen-line', 'Đổi tên', 'F2'), item('folder', 'Hiện trong thư mục'), '<hr>', item('x', 'Gỡ khỏi Zbook'), w=200)
reading = lambda name=GT, zoom=1: pane(tab(GT, active=True), well(paper_expectation(zoom=zoom)), pdf_status(zoom=round(zoom*100)), True)
write('library/ProjectMenu', 'Đổi project từ góc trái trên', 1200, 750, app(sidebar(GT, (GT,)), [reading()], at(8, 38, pm) + at(334, 88, sub, 9)))
write('library/RemoveProject', 'Gỡ project: chỉ rời khỏi danh sách', 1200, 750, app(sidebar(GT, (GT,)), [reading()], modal('Gỡ “Giải tích 1” khỏi Zbook?',
    '<div class="sec" style="text-wrap:pretty">Thư mục ghi chú và các PDF vẫn nằm trên máy. Tiến độ và highlight được giữ lại, bạn có thể mở lại thư mục này bất cứ lúc nào.</div>', btn('Giữ lại') + btn('Gỡ khỏi Zbook', 'primary'), 420, top=250)))

# ---------- 3. Hai nhóm trong sidebar ----------
W, H = 1200, 750
drop_side = f'<div style="position:absolute;z-index:5;left:4px;top:118px;width:248px;height:206px;border-radius:6px;box-shadow:inset 0 0 0 2px var(--accent);background:var(--accent-soft);pointer-events:none"></div>'
write('library/AddDrop', 'Thả PDF vào sidebar: thêm vào project, không đổi trang đang đọc', W, H, app(sidebar(GT, (GT,)), [reading()],
      drop_side + at(150, 292, f'<div class="z-tip" style="background:var(--accent);color:var(--accent-on);font-weight:500">Thêm 3 PDF vào Xác suất</div>', 10) + stack_ghost(3, 140, 244, 'Xích Markov') + pointer(130, 236)))
def bench(side, over='', w=560, h=600): return f'<div style="display:flex;height:100%;background:var(--bg-surface);position:relative">{side}{over}</div>'
def small(path, title, side, over='', w=560, h=600): write(path, title, w, h, bench(side, over))
rmenu = lambda n, k='pdf': row(n, k, more=True, state='is-hover').replace('class="z-ibtn sm "', 'class="z-ibtn sm is-hover"')
# hàng PDF đầu tiên ở y=114, mỗi hàng 29; nhóm ghi chú sau PDF 12 + 28
small('library/MenuPdf', 'Thao tác với PDF: nút … hoặc chuột phải', sidebar(body=sbody(pdf_rows(PN=rmenu(PN)), note_rows())),
      at(222, 208, menu(item('columns-2', 'Mở bên cạnh', 'Alt bấm'), item('notebook-pen', 'Mở ghi chú kèm'), '<hr>', item('book-open-check', 'Đánh dấu đã đọc'), item('pen-line', 'Đổi tên hiển thị', 'F2'), item('folder', 'Hiện trong thư mục'), '<hr>', item('x', 'Gỡ khỏi project', 'Del'))))
small('library/MenuNote', 'Thao tác với ghi chú', sidebar(body=sbody(pdf_rows(), [srow(KV, 'note'), srow(PP, 'note'), rmenu(LS, 'note'), srow(CH, 'note')])),
      at(222, 420, menu(item('columns-2', 'Mở bên cạnh', 'Alt bấm'), item('pen-line', 'Đổi tên', 'F2'), item('folder', 'Hiện trong thư mục'), '<hr>', item('trash-2', 'Chuyển vào Thùng rác', 'Del', danger=True))))
def rename(name, kind, sel): return f'<div class="z-row" style="padding:0 4px 0 10px">{kind_icon(kind)}<span style="flex:1;height:24px;display:flex;align-items:center;padding:0 6px;margin-left:-6px;border-radius:4px;background:var(--bg-surface);box-shadow:inset 0 0 0 2px var(--accent)"><span style="background:color-mix(in srgb,var(--accent) 25%,transparent)">{sel}</span></span></div>'
small('library/NewNote', 'Ghi chú mới: đặt tên tại chỗ, Enter để viết ngay', sidebar(body=sbody(pdf_rows(), note_rows() + [rename('', 'note', 'Ghi chú mới')])), w=400)
ins = '<div style="position:relative;height:0"><span style="position:absolute;left:4px;right:4px;top:-1.5px;height:2px;border-radius:1px;background:var(--accent)"></span><span style="position:absolute;left:0;top:-4px;width:7px;height:7px;border-radius:50%;box-shadow:inset 0 0 0 2px var(--accent);background:var(--bg-chrome)"></span></div>'
rr = pdf_rows(BT=srow(BT, meta='15%', state='is-dragging')); rr.insert(1, ins)
small('library/Reorder', 'Kéo để xếp theo thứ tự học', sidebar(body=sbody(rr, note_rows(), npdf=6)), ghost(BT, 'pdf', 120, 148) + pointer(110, 140), w=400)
small('library/Collapsed', 'Gập một nhóm', sidebar(body=sbody([], note_rows(KV), npdf=6, open_=(False, True))), w=400)
MANY = [f'Chương {i}. {t}' for i, t in enumerate(['Không gian xác suất', 'Biến ngẫu nhiên', 'Phân phối đồng thời', 'Kỳ vọng', 'Hàm đặc trưng', 'Hội tụ', 'Luật số lớn', 'Định lý giới hạn', 'Xích Markov', 'Martingale', 'Chuyển động Brown', 'Tích phân Itô'], 1)]
many = (head(276, 9840) + group('PDF', 50, '', 'Thêm PDF') + f'<div style="flex:1;min-height:0;position:relative;overflow:hidden"><div style="display:flex;flex-direction:column;gap:1px;padding:0 6px">{"".join(srow(n, meta="" if i > 3 else ["88%","62%","30%","12%"][i]) for i, n in enumerate(MANY))}</div><i style="position:absolute;right:2px;top:2px;width:4px;height:70px;border-radius:2px;background:var(--border-control);opacity:.6"></i></div>'
        f'<div style="border-top:1px solid var(--border-subtle);padding:4px 0 8px">{group("Ghi chú", 4, "".join(note_rows()), "Ghi chú mới")}</div>')
small('library/Many', '50 PDF: nhóm PDF cuộn riêng, Ghi chú luôn thấy được', sidebar(body=f'<div style="height:100%;display:flex;flex-direction:column">{many}</div>', foot=f'<span style="display:inline-flex;align-items:center;gap:6px">{ring(30)}Đang kiểm tra 15/50 file</span>'), w=400)

# ---------- 4. Chuyển file nhanh ----------
def hi(name, part):
    i = name.lower().find(part.lower()) if part else -1
    return name if i < 0 else f'{name[:i]}<b style="font-weight:600;color:var(--accent)">{name[i:i+len(part)]}</b>{name[i+len(part):]}'
def orow(name, kind, meta='', on=False, part=''): return f'<button class="z-row {"is-selected" if on else ""}" style="height:32px">{kind_icon(kind)}<span class="name ell" style="font-weight:400">{hi(name, part)}</span><span class="meta">{meta}</span></button>'
def crow(ic, name, keys='', on=False, meta=''): return f'<button class="z-row {"is-selected" if on else ""}" style="height:32px"><span class="sec" style="display:inline-flex">{icon(ic)}</span><span class="name ell" style="font-weight:400">{name}</span><span class="meta">{keys}</span></button>'
def omni(q, rows_, foot, w=560):
    return (f'<div class="z-float" role="dialog" aria-label="Mở nhanh" style="width:{w}px;padding:8px;display:flex;flex-direction:column;gap:6px">{field(q, "Tìm hoặc mở file", state="is-focus", label="Tên file")}'
            f'<div style="display:flex;flex-direction:column;gap:1px">{"".join(rows_)}</div><div class="t-small ter" style="display:flex;gap:16px;padding:6px 10px 2px;border-top:1px solid var(--border-subtle)">{foot}</div></div>')
def hint(k, t): return f'<span style="display:inline-flex;align-items:center;gap:6px">{kbd(*k)}{t}</span>'
FT = hint(['Enter'], 'Mở') + hint(['Ctrl', 'Enter'], 'Mở bên cạnh') + '<span style="flex:1"></span>' + hint(['&gt;'], 'Lệnh')
recent = [orow(BT, 'pdf', 'tr. 23', True), orow(KV, 'note', 'Đang mở bên phải'), orow(GT, 'pdf', 'Đang mở bên trái'), orow(PN, 'pdf', 'tr. 47'), orow(CH, 'note', 'Hôm qua'), orow(BG, 'pdf', 'tr. 38'), orow(PP, 'note', '20 tháng 12')]
def two(paper='original'): return [pane(tab(GT, active=True) + tab(BT, preview=True), well(paper_expectation(paper)), pdf_status(zoom=100), flex=55), pane(tab(KV, 'note', True), note_expectation(), note_status(), True, flex=45)]
def omni_at(o): return f'<div style="position:absolute;z-index:8;top:40px;left:50%;transform:translateX(-50%)">{o}</div>'
write('library/QuickOpen', 'Ctrl P: file vừa rời đi đứng đầu, Enter là quay lại', 1440, 900, app(sidebar(KV, (GT,)), two(), omni_at(omni('', recent, FT))))
write('library/QuickOpenDark', 'Ctrl P, bản tối', 1440, 900, app(sidebar(KV, (GT,)), two('dark'), omni_at(omni('', recent, FT))), theme='dark')
def popup(path, title, o, h): write(path, title, 640, h, f'<div style="height:100%;background:var(--bg-sunken);display:grid;place-items:center">{o}</div>')
content_row = lambda q, on=False: crow('scan-search', f'Tìm “{q}” trong nội dung', 'Ctrl Shift F', on)
popup('library/QuickType', 'Gõ không dấu vẫn ra', omni('ky vong', [orow(KV, 'note', 'Đang mở bên phải', True, 'Kỳ vọng'), content_row('ky vong')], FT), 240)
popup('library/QuickFuzzy', 'Gõ chữ đầu: “bt”', omni('bt', [f'<button class="z-row is-selected" style="height:32px">{kind_icon("pdf")}<span class="name ell" style="font-weight:400"><b style="font-weight:600;color:var(--accent)">B</b>ài <b style="font-weight:600;color:var(--accent)">t</b>ập có lời giải</span><span class="meta">tr. 23</span></button>',
      f'<button class="z-row" style="height:32px">{kind_icon("pdf")}<span class="name ell"><b style="font-weight:600;color:var(--accent)">B</b>ài giảng <b style="font-weight:600;color:var(--accent)">t</b>uần 5</span><span class="meta">tr. 38</span></button>', content_row('bt')], FT), 240)
popup('library/QuickNone', 'Không có file nào khớp', omni('định lý 4.5', ['<div class="sec" style="padding:8px 10px">Không có file nào tên như vậy.</div>', content_row('định lý 4.5', True), crow('plus', 'Tạo ghi chú “định lý 4.5”')], hint(['Enter'], 'Chọn') + hint(['Esc'], 'Đóng')), 240)
popup('library/Commands', 'Bảng lệnh: gõ &gt;'.replace('&gt;', '>'), omni('> ', [crow('columns-2', 'Chia hai pane', 'Ctrl \\', True), crow('notebook-pen', 'Ghi chú mới', 'Ctrl N'), crow('file-plus', 'Thêm PDF vào project'), crow('panel-left', 'Ẩn sidebar', 'Ctrl Shift B'), crow('house', 'Về trang tổng quan của project'), crow('library', 'Đổi project'), crow('moon', 'Đổi giao diện sáng hoặc tối'), crow('settings', 'Mở cài đặt')], hint(['Enter'], 'Chạy lệnh') + hint(['Esc'], 'Đóng')), 440)

# ---------- 5. Rỗng, thiếu, lỗi ----------
def center(ic, title, body, acts, color='var(--text-secondary)', w=440, extra=''):
    return f'<div style="height:100%;display:grid;place-items:center"><div style="width:{w}px;display:flex;flex-direction:column;gap:12px;margin-top:-60px"><span style="color:{color}">{icon(ic, 24)}</span><div class="t-title" style="font-size:17px;line-height:24px">{title}</div><div class="sec" style="text-wrap:pretty">{body}</div>{extra}<div style="display:flex;gap:8px;margin-top:8px">{acts}</div></div></div>'
empty_body = col(group('PDF', 0, f'<div class="z-dropzone" style="height:116px;margin:2px 4px"><span>{icon("upload")}</span><span>Thả PDF vào đây<br>hoặc {link("chọn file")}</span></div>', 'Thêm PDF'), group('Ghi chú', 0, f'<div style="padding:2px 4px">{btn("Ghi chú mới", "", "plus", style="width:100%")}</div>', 'Ghi chú mới'), gap=12)
write('library/EmptyProject', 'Project rỗng', W, H, app(sidebar(body=empty_body, ocr=0, foot=' '), [main_area(center('library', 'Giải tích 1 chưa có tài liệu', 'Thả PDF vào bất kỳ đâu trong cửa sổ này. Bạn cũng có thể viết ghi chú trước rồi thêm PDF sau.', ''))], title=titlebar('Giải tích 1')))
path_ = lambda p: f'<div style="display:flex;align-items:center;gap:8px;min-height:32px;padding:6px 10px;border-radius:6px;background:var(--bg-sunken)">{icon("folder")}<span style="overflow-wrap:anywhere">{p}</span></div>'
miss_side = sidebar(body=sbody(pdf_rows(PN=srow(f'<span style="color:var(--text-secondary)">{PN}</span>', meta=MISSING, state='is-selected is-missing')), note_rows()))
write('library/FileMissing', 'File gốc bị dời hoặc xóa', W, H, app(miss_side, [pane(tab(GT) + tab(PN, active=True), pane_msg('file-question', 'Không tìm thấy file', 'Lần cuối thấy ở D:\\Tài liệu\\Probability notes.pdf. Highlight, ghi chú và tiến độ vẫn còn.', btn('Gỡ khỏi project') + btn('Tìm lại', 'primary', 'folder-open'), 'warn'), '<div class="z-status"></div>', True)]))
usb = '<span style="display:inline-flex;align-items:center;gap:4px">' + icon('hard-drive', 14) + 'Ổ E:</span>'
write('library/DriveOff', 'Ổ đĩa ngoài chưa cắm', W, H, app(sidebar(body=sbody(pdf_rows(BT=srow(BT, meta=usb, state='is-selected', style='color:var(--text-secondary)'), TK=srow(TK, meta=usb, style='color:var(--text-secondary)')), note_rows())), [pane(tab(GT) + tab(BT, active=True), pane_msg('hard-drive', 'Ổ đĩa E: chưa được kết nối', '2 PDF trong project nằm trên ổ này. Cắm ổ vào thì file tự mở lại ở trang 23. Trong lúc đó bạn vẫn tìm được chữ trong hai file này.', btn('Tìm ở nơi khác', '', 'folder-open')), '<div class="z-status"></div>', True)]))
def cmp(t, name, pages, date, tone=''): return f'<div style="flex:1;padding:12px;border-radius:8px;box-shadow:inset 0 0 0 1px var(--border-subtle);display:flex;flex-direction:column;gap:4px"><span class="t-label sec">{t}</span><span style="font-weight:500" class="ell">{name}</span><span class="num">{pages} trang</span><span class="ter t-label">{date}</span></div>'
write('library/DifferentFile', 'Tìm lại nhưng nội dung khác', W, H, app(miss_side, [pane(tab(GT) + tab(PN, active=True), pane_msg('file-question', 'Không tìm thấy file', 'Lần cuối thấy ở D:\\Tài liệu\\Probability notes.pdf. Highlight, ghi chú và tiến độ vẫn còn.', btn('Gỡ khỏi project') + btn('Tìm lại', 'primary', 'folder-open'), 'warn'), '<div class="z-status"></div>', True)],
      modal('File này khác với file cũ', line(cmp('File cũ', 'Probability notes.pdf', 212, 'Thêm ngày 2 tháng 11'), cmp('File vừa chọn', 'Probability notes v2.pdf', 230, 'Sửa ngày 18 tháng 12'), gap=12) + '<div class="sec" style="text-wrap:pretty">Nếu thay, tiến độ và highlight được giữ theo số trang nên có thể lệch vài trang.</div>', btn('Chọn file khác') + btn('Thêm thành PDF riêng') + btn('Thay file cũ', 'primary'), 500, top=220)))
write('library/Duplicate', 'Thêm file đã có: chọn sáng file cũ', W, H, app(sidebar(body=sbody(pdf_rows(GT=srow(GT, meta='40%', state='is-open'), TK=srow(TK, state='is-selected', style='box-shadow:inset 0 0 0 2px var(--accent)')), note_rows())), [reading()], toast_at(toast('Thống kê nhập môn đã có trong project', 'Mở'))))
write('library/Skipped', 'Thả lẫn file không phải PDF', W, H, app(sidebar(GT, (GT,)), [reading()], toast_at(toast('Đã thêm 3 PDF. Bỏ qua 2 file không phải PDF.', 'Xem'))))
write('library/RemovedPdf', 'Gỡ PDF: không hỏi trước, có Hoàn tác', W, H, app(sidebar(body=sbody(pdf_rows(GT=srow(GT, meta='40%', state='is-selected'), BT=None), note_rows(), top=head(READ-23, TOTAL-156))), [reading()], toast_at(toast(f'Đã gỡ {BT}. File gốc vẫn còn trên máy.', 'Hoàn tác'))))
write('library/TrashedNote', 'Xóa ghi chú: vào Thùng rác của máy', W, H, app(sidebar(body=sbody(pdf_rows(GT=srow(GT, meta='40%', state='is-selected')), [srow(n, 'note') for n in NOTES if n != LS])), [reading()], toast_at(toast(f'Đã chuyển {LS} vào Thùng rác'))))
folder_note = f'<span class="t-label" style="display:flex;align-items:center;gap:6px;color:var(--text-secondary)">{icon("info", 14)}Thư mục này đã có 4 ghi chú. Chúng sẽ hiện trong project.</span>'
write('library/FolderExists', 'Thư mục đã có sẵn ghi chú', W, H, app('', [welcome()], namebox(folder_note), title=bare_title()))

if os.path.exists(os.path.join(ROOT, 'src', 'library_proto.py')): exec(open(os.path.join(ROOT, 'src', 'library_proto.py'), encoding='utf-8').read()); PROTO = [('Bản chạy thử: bấm Play, kéo xếp file, Ctrl P mở nhanh, gỡ và hoàn tác', ['library/Prototype'])]
else: PROTO = []
layout('library', PROTO + [
    ('Bắt đầu một chủ đề', ['library/Welcome', 'library/WelcomeDrop', 'library/NameProject', 'library/JustAdded']),
    ('Quay lại học tiếp và đổi project', ['library/Home', 'library/HomeDark', 'library/ProjectMenu', 'library/RemoveProject']),
    ('Hai nhóm: PDF và Ghi chú', ['library/AddDrop', 'library/MenuPdf', 'library/MenuNote', 'library/NewNote', 'library/Reorder', 'library/Collapsed', 'library/Many']),
    ('Chuyển file nhanh', ['library/QuickOpen', 'library/QuickOpenDark', 'library/QuickType', 'library/QuickFuzzy', 'library/QuickNone', 'library/Commands']),
    ('Rỗng, thiếu file, hoàn tác', ['library/EmptyProject', 'library/FileMissing', 'library/DriveOff', 'library/DifferentFile', 'library/Duplicate', 'library/Skipped', 'library/RemovedPdf', 'library/TrashedNote', 'library/FolderExists'])])
