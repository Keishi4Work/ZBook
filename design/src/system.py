"""Tab Tiến độ, việc nền, cài đặt (page id: system). Chạy: python3 design/src/system.py"""
import sys, os; sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from zb import *
GT, BG, PN, BT, DT, TK = [p[0] for p in PDFS]
KV = 'Kỳ vọng có điều kiện'
Q = chr(34)
SP = '<span style="flex:1"></span>'
def col(*x, gap=8, st=''): return f'<div style="display:flex;flex-direction:column;gap:{gap}px;{st}">{"".join(x)}</div>'
def hz(*x, gap=8, st=''): return f'<div style="display:flex;align-items:center;gap:{gap}px;{st}">{"".join(x)}</div>'
def sec(t, cls=''): return f'<span class="sec {cls}">{t}</span>'
def lab(t): return f'<span class="t-label sec">{t}</span>'

# ============ TIẾN ĐỘ ============
def strip(segs, total, h=6, off=False):
    """Dải trang: đoạn tô là trang đã đọc, đúng vị trí trong file (cùng dữ liệu với dải cạnh thanh cuộn)."""
    if off: return f'<span style="display:block;height:{h}px;border-radius:{h//2}px;box-shadow:inset 0 0 0 1px var(--border-subtle)"></span>'
    b = ''.join(f'<i style="position:absolute;top:0;bottom:0;left:{(a-1)*100/total:.2f}%;width:{(z-a+1)*100/total:.2f}%;background:var(--read)"></i>' for a, z in segs)
    return f'<span style="display:block;position:relative;height:{h}px;border-radius:{h//2}px;overflow:hidden;background:color-mix(in srgb,var(--text-primary) 12%,transparent)">{b}</span>'
CH = [  # chương, trang đầu, trang cuối, đoạn trang đã đọc, đã diễn đạt, còn vướng
    ('1. Không gian xác suất', 1, 47, [(1, 47)], 3, 0), ('2. Biến ngẫu nhiên', 48, 91, [(1, 44)], 4, 1),
    ('3. Phân phối đồng thời', 92, 120, [(1, 27)], 2, 0), ('4. Kỳ vọng', 121, 159, [(1, 22)], 4, 1),
    ('5. Bất đẳng thức', 160, 187, [], 0, 0), ('6. Luật số lớn', 188, 225, [], 0, 0),
    ('7. Định lý giới hạn trung tâm', 226, 270, [], 0, 0), ('8. Xích Markov', 271, 317, [], 0, 0),
    ('9. Quá trình Poisson', 318, 369, [(1, 28)], 1, 0), ('Phụ lục', 370, 391, [], 0, 0), ('Lời giải chọn lọc', 392, 420, [], 0, 0)]  # cùng mục lục với tab Đọc PDF
SKIP = 391 - 370 + 1
assert sum(b - a + 1 for c in CH for a, b in c[3]) == PDFS[0][2] and sum(c[4] for c in CH) == PDFS[0][3] and CH[-1][2] == PDFS[0][1]
SEG = {GT: [(c[1] + a - 1, c[1] + b - 1) for c in CH for a, b in c[3]], BG: [(1, 38)], PN: [(1, 31), (60, 75)], BT: [(1, 23)]}
NOTOC = {BG, DT}  # không có mục lục nên không mở ra được, như pdf/NoOutline
STUCK = {GT: 2, BT: 1}
def grid(narrow): return 'display:grid;align-items:center;column-gap:8px;grid-template-columns:' + ('16px 16px minmax(0,1fr) 88px 56px 32px 32px 24px' if narrow else '16px 16px minmax(0,1fr) 176px 60px 56px 48px 24px')
def cnt(n): return f'<span class="num" style="text-align:right">{n}</span>' if n else '<span></span>'
def tri(op): return f'<button class="z-ibtn sm" style="width:20px;height:24px;margin-left:-4px" aria-label="{"Gập" if op else "Mở"} danh sách chương" aria-expanded="{"true" if op else "false"}">{icon("chevron-down" if op else "chevron-right",14)}</button>'
def doc_row(p, narrow, op=False, zero=False, done=False, total=None):
    n, tot, rd, ex = p; tot = total or tot
    if zero: rd = ex = 0
    s = strip(SEG.get(n, []), tot) if rd else '<span class="t-label ter">Chưa bắt đầu</span>'
    r = (f'<div class="z-row" style="{grid(narrow)};height:36px;padding:0 6px">{tri(op) if n not in NOTOC else '<span></span>'}{kind_icon("pdf")}<span class="ell" style="font-weight:500">{n}</span>{s}'
         f'<span class="num sec" style="text-align:right">{rd or ""}{"/" if rd else ""}{tot}</span>{cnt(ex)}{cnt(0 if zero else STUCK.get(n, 0))}{ibtn("ellipsis", "Đánh dấu " + n, sm=True)}</div>')
    if rd == tot and not zero:
        r += (f'<div style="display:flex;align-items:center;gap:8px;padding:0 6px 8px 54px">' + (tag('Đã xong', 'ok', 'check') + btn('Hoàn tác', 'ghost', style='height:24px') if done else
              f'<span class="sec">Đã đọc hết các trang.</span>{btn("Đánh dấu đã xong", ic="check", style="height:24px;padding:0 10px")}') + '</div>')
    return r
def ch_row(c, narrow, state='', skip=False, pick=None):
    n, a, z, seg, ex, st = c
    if pick is not None: seg, ex, st = [], 0, 0
    tot = z - a + 1; rd = sum(y - x + 1 for x, y in seg)
    return (f'<div class="z-row {state}" style="{grid(narrow)};height:30px;padding:0 6px"><span></span>{check(n in pick) if pick is not None else "<span></span>"}<span class="ell {"ter" if skip else ""}">{n}</span>'
            f'{strip(seg, tot, 4, skip) if pick is None else "<span></span>"}<span class="num ter" style="text-align:right">{"Bỏ qua" if skip else f"{rd}/{tot}" if rd else tot}</span>{cnt(ex)}{cnt(st)}{ibtn("ellipsis", "Đánh dấu " + n, "is-hover" if state else "", sm=True) if pick is None else "<span></span>"}</div>')
def docs(narrow=False, zero=False, op=True, hover=None, skip=False, done=False, pick=None):
    hd = f'<div class="t-small ter" style="{grid(narrow)};padding:0 6px;height:24px"><span></span><span></span><span>Tài liệu</span><span></span><span style="text-align:right">Trang</span>' + (f'<span style="justify-self:end" title="Đoạn đã diễn đạt">{icon("pen-line",14,label="Đoạn đã diễn đạt")}</span><span style="justify-self:end" title="Đoạn còn vướng">{icon("flag",14,label="Đoạn còn vướng")}</span>' if narrow else '<span style="text-align:right">Diễn đạt</span><span style="text-align:right">Vướng</span>') + '<span></span></div>'
    b = ''
    for p in PDFS:
        o = op and p[0] == GT and (not zero or pick is not None)
        d = doc_row(p, narrow, o, zero, done, 420 - SKIP if skip and p[0] == GT else None)
        if pick is not None: d = d.replace(kind_icon('pdf'), check(p[0] in pick), 1)
        b += d
        if o: b += '<div style="padding-bottom:8px">' + ''.join(ch_row(c, narrow, 'is-hover' if c[0] == hover else '', skip and c[0] == 'Phụ lục', pick) for c in CH) + '</div>'
    return f'<section aria-label="Tài liệu">{hd}<div style="border-top:1px solid var(--border-subtle);padding-top:4px">{b}</div></section>'
def passage(txt, src, own=False, act=''):
    f = 'font:400 14px/22px var(--font-ui)' if own else 'font:400 15px/23px var(--font-read)'
    return f'<div style="display:flex;flex-direction:column;gap:6px;padding:12px 0;border-bottom:1px solid var(--border-subtle)"><span style="{f}">{txt}</span><div style="display:flex;align-items:center;gap:6px">{chip(src)}{SP}{act}</div></div>'
ro = btn('Đã rõ', 'ghost', 'check', style='height:24px;margin-right:-8px')
STUCKS = [('Xét kết quả lần tung đầu tiên, ta có <span style="white-space:nowrap">E[<i>N</i>] = 1 + ' + frac(1, 2) + ' · E[<i>N</i>]</span>', 'Giáo trình Xác suất · 142'),
          ('Khi <i>n</i> lớn và <i>np</i> không đổi, phân phối nhị thức tiến về phân phối Poisson', 'Giáo trình Xác suất · 71'),
          ('Tính số lần gieo trung bình bằng cách xét kết quả lần gieo đầu tiên', 'Bài tập có lời giải · 23')]
SAID = [('Khi biết <i class="v">Y</i> thì mình tính trung bình <i class="v">X</i> trong nhóm đó.', 'Giáo trình Xác suất · 142'), ('Biết biến cố này xảy ra mà xác suất biến cố kia không đổi thì hai cái độc lập.', 'Giáo trình Xác suất · 31'),
        ('Phương sai đo độ tản quanh trung bình, không phải quanh số 0.', 'Bài giảng tuần 5 · 12')]
def passages(on=0):
    s = f'<div>{seg(["Còn vướng 3", f"Đã diễn đạt {EXPRESSED}"], on)}</div>'
    if on == 0: b = ''.join(passage(t, c, act=ro) for t, c in STUCKS)
    else: b = ''.join(passage(t, c, True) for t, c in SAID) + f'<div style="padding-top:8px;margin-left:-8px">{btn(f"Xem thêm {EXPRESSED-3} đoạn", "ghost")}</div>'
    return f'<section aria-label="Đoạn văn">{s}{b}</section>'
def progress_view(narrow=False, zero=False, on=0, hover=None, skip=False, done=False, op=True, pick=None):
    tot = TOTAL - SKIP if skip else TOTAL
    if zero:
        head = col('<h1 style="margin:0;font:600 20px/28px var(--font-ui)">Tiến độ</h1>', f'<span class="sec">Chưa bắt đầu. {len(PDFS)} PDF, {vn(TOTAL)} trang.</span>', gap=4)
        side = col('<span class="t-title">Đã đọc trước phần nào?</span>', '<span class="sec">Đánh dấu chương hoặc file đã đọc, để AI biết bạn đã học phần đó.</span>', f'<div style="margin-top:4px">{btn("Chọn phần đã đọc", ic="list-checks")}</div>', gap=6)
        act = btn('Mở PDF đầu tiên', 'primary', 'book-open')
        if pick is not None: side = '<span class="sec">Đánh dấu nhầm thì sửa lại được bất cứ lúc nào.</span>'; act = ''
    else:
        head = col('<h1 style="margin:0;font:600 20px/28px var(--font-ui)">Tiến độ</h1>', f'<span class="sec num">Đã đọc {READ} trên {vn(tot)} trang, {round(READ*100/tot)}%</span>', gap=4)
        side = passages(on); act = btn(f'Đọc tiếp {GT}, trang 142', 'primary', 'book-open')
    top = f'<div style="display:flex;align-items:flex-start;justify-content:space-between;gap:16px">{head}{act}</div>' + ('' if zero else f'<div style="margin-top:12px">{progress(READ*100/tot)}</div>')
    d = docs(narrow, zero, op, hover, skip, done, pick)
    body = col(d, side, gap=28) if narrow else f'<div style="display:grid;grid-template-columns:minmax(0,1fr) 304px;gap:48px;align-items:start">{d}<div style="padding-top:{"24px" if zero else "0"}">{side}</div></div>'
    return f'<div style="max-width:1080px;margin:0 auto;padding:{"24px 24px" if narrow else "32px 32px"};display:flex;flex-direction:column;gap:{24 if narrow else 28}px"><div>{top}</div>{body}</div>'
def ptab(active=True): return (f'<div class="z-tab {"is-active" if active else ""}">{icon("gauge",14)}<span class="ell">Tiến độ</span><span class="x">{ibtn("x","Đóng Tiến độ",sm=True,size=12)}</span></div>')
def pstatus(t='Tự ghi khi bạn đọc, sửa tay được'): return f'<div class="z-status"><span>{t}</span></div>'

# ============ VIỆC NỀN ============
def foot(txt='Đang nhận dạng chữ', pre=None, on=False, tone=''):
    pre = ring(128*100/340) if pre is None else pre
    return f'<button aria-label="Việc nền: {txt}" aria-expanded="{"true" if on else "false"}" style="display:inline-flex;align-items:center;gap:6px;height:22px;padding:0 6px;margin-left:-6px;border-radius:var(--r-sm);{"background:var(--bg-pressed);color:var(--text-primary);" if on else ""}{f"color:var(--{tone});" if tone else ""}">{pre}{txt}</button>'
def job(ic, title, sub, pct=None, act='', tone='', spin=False):
    c = f'var(--{tone})' if tone else 'var(--text-secondary)'
    bar = '' if pct is None else f'<div style="margin-top:4px">{progress(pct)}</div>'
    return (f'<div style="display:flex;gap:10px;padding:10px 8px 10px 12px">{icon(ic,16,"z-spin" if spin else "",f"color:{c};margin-top:2px")}'
            f'<div style="flex:1;min-width:0;display:flex;flex-direction:column;gap:2px"><span class="ell" style="font-weight:500">{title}</span><span class="t-label num" style="color:{c if tone else "var(--text-secondary)"}">{sub}</span>{bar}</div>'
            f'<div style="display:flex;align-items:flex-start;gap:2px">{act}</div></div>')
hr = '<div style="height:1px;background:var(--border-subtle)"></div>'
def jobs(*items, head='', note='', style='', back=None):
    h = f'<div style="display:flex;align-items:center;gap:8px;height:36px;padding:0 6px 0 {4 if back else 12}px;border-bottom:1px solid var(--border-subtle);font:500 12px/16px var(--font-ui)">{ibtn("arrow-left","Quay lại việc nền",sm=True,size=14) if back else ""}<span class="ell">{back or "Việc nền"}</span>{SP}{head}</div>'
    n = f'{hr}<div class="t-label sec" style="padding:8px 12px">{note}</div>' if note else ''
    return f'<section class="z-float" role="dialog" aria-label="Việc nền" style="width:360px;{style}">{h}{hr.join(items)}{n}</section>'
pau, go = ibtn('pause', 'Tạm dừng', sm=True, size=14), ibtn('play', 'Tiếp tục', sm=True, size=14)
stop = ibtn('x', 'Hủy tải', sm=True, size=14)
allp = btn('Dừng tất cả', 'ghost', style='height:24px;font:500 12px/16px var(--font-ui)')
wait = lambda: job('clock', TK, 'Đang chờ, 12 trang lỗi phông chữ')
J_RUN = lambda: jobs(job('scan-text', DT, 'Nhận dạng chữ 128/340, còn khoảng 5 phút', 128*100/340, pau), wait(), job('download', 'Bolt E4B', 'Đã tải 3,8/6,2 GB, còn khoảng 6 phút', 62, pau + stop), head=allp, note='Trang bạn đang xem luôn được làm trước.')
J = {
 'JobIdle': ('Không có việc nào', jobs(col(icon('check', 16, style='color:var(--success)'), '<span>Mọi trang đều tìm được</span>', '<span class="t-label sec">Đề thi các năm (scan) vừa nhận dạng xong 340 trang</span>', gap=4, st='align-items:center;text-align:center;padding:24px 16px'))),
 'JobAi': ('AI đang trả lời: OCR tự nhường, tự chạy lại', jobs(job('scan-text', DT, 'Tạm nghỉ khi AI trả lời, 128/340', 128*100/340, pau), wait())),
 'JobPaused': ('Người dùng tạm dừng', jobs(job('pause', DT, 'Đã tạm dừng ở 128/340', 128*100/340, go), wait(), head=btn('Tiếp tục tất cả', 'ghost', style='height:24px;font:500 12px/16px var(--font-ui)'), note='Trang chưa nhận dạng vẫn đọc được, chỉ chưa tìm và chưa hỏi AI được.')),
 'JobErrors': ('Xong nhưng còn trang lỗi', jobs(job('triangle-alert', DT, '3 trang chưa nhận dạng được', None, btn('Xem', 'ghost', style='height:24px') + btn('Thử lại', 'ghost', style='height:24px'), 'warning'), note='337 trang còn lại đã tìm được.')),
 'JobErrorPages': ('Danh sách trang lỗi, bấm để mở trang', jobs(''.join(f'<button class="z-row" style="height:32px;padding:0 12px"><span class="num" style="width:64px;white-space:nowrap">Trang {n}</span><span class="t-label sec ell" style="flex:1">{r}</span>{icon("arrow-up-right",14,style="color:var(--text-tertiary)")}</button>' for n, r in [(61, 'Ảnh trang bị hỏng'), (203, 'Quá 60 giây chưa xong'), (204, 'Quá 60 giây chưa xong')]), back=DT, head=btn('Thử lại 3 trang', 'ghost', 'rotate-cw', style='height:24px;font:500 12px/16px var(--font-ui)'))),
 'JobIndex': ('Dựng lại chỉ mục tìm kiếm', jobs(job('scan-search', 'Dựng lại chỉ mục tìm kiếm', '610/1.454 trang, còn khoảng 1 phút', 42), note='Kết quả tìm kiếm có thể thiếu trong lúc này. Không phải nhận dạng chữ lại.')),
 'JobDisk': ('Hết dung lượng đĩa', jobs(job('hard-drive', 'Ổ C: đã đầy', 'Đã dừng việc nền. Cần trống thêm khoảng 200 MB', None, btn('Thử lại', 'ghost', style='height:24px'), 'danger'), job('scan-text', DT, 'Đang chờ, 128/340', 128*100/340))),
 'JobOffline': ('Mất mạng khi tải model', jobs(job('wifi-off', 'Bolt E4B', 'Mất mạng, sẽ tải tiếp từ 3,8/6,2 GB', 62, stop, 'warning'), job('scan-text', DT, 'Nhận dạng chữ 128/340, còn khoảng 5 phút', 128*100/340, pau))),
}

# ============ CÀI ĐẶT ============
def block(title, body, sub=''):
    return f'<section style="display:flex;flex-direction:column;gap:10px"><div style="display:flex;flex-direction:column;gap:2px"><h2 style="margin:0;font:600 13px/20px var(--font-ui)">{title}</h2>{f"<span class={Q}t-label sec{Q}>{sub}</span>" if sub else ""}</div>{body}</section>'
def line(title, sub, right): return f'<div style="display:flex;align-items:center;gap:16px;min-height:44px"><div style="flex:1;min-width:0;display:flex;flex-direction:column;gap:2px"><span style="font-weight:500">{title}</span>{f"<span class={Q}t-label sec{Q}>{sub}</span>" if sub else ""}</div>{right}</div>'
NAV = [('palette', 'Giao diện'), ('lightbulb', 'AI học tập'), ('hard-drive', 'Dữ liệu')]
def settings(on, body, h=600):
    nav = ''.join(f'<button class="z-row {"is-selected" if i == on else ""}"{" aria-current=" + Q + "page" + Q if i == on else ""}>{icon(ic,16,style="color:var(--text-secondary)")}<span class="name">{t}</span></button>' for i, (ic, t) in enumerate(NAV))
    return (f'<div class="z-float" role="dialog" aria-label="Cài đặt" style="width:800px;height:{h}px;border-radius:var(--r-xl);overflow:hidden;display:flex">'
            f'<nav aria-label="Mục cài đặt" style="width:184px;flex:none;background:var(--bg-chrome);border-right:1px solid var(--border-subtle);padding:16px 8px;display:flex;flex-direction:column;gap:2px"><span class="t-title" style="padding:0 10px 10px">Cài đặt</span>{nav}</nav>'
            f'<div style="flex:1;min-width:0;display:flex;flex-direction:column"><div style="display:flex;align-items:center;justify-content:space-between;padding:12px 12px 0 28px"><h1 class="t-title" style="margin:0">{NAV[on][1]}</h1>{ibtn("x","Đóng cài đặt (Esc)")}</div>'
            f'<div style="flex:1;min-height:0;overflow:hidden;padding:12px 28px 24px;display:flex;flex-direction:column;gap:24px">{body}</div></div></div>')
def over(x): return f'<div style="position:absolute;inset:0;z-index:8;display:grid;place-items:center;background:color-mix(in srgb,black 36%,transparent)">{x}</div>'

def radio(on): return f'<span role="radio" aria-checked="{"true" if on else "false"}" style="flex:none;width:16px;height:16px;border-radius:50%;margin-top:2px;box-shadow:inset 0 0 0 {"5px var(--accent)" if on else "1.5px var(--border-control)"}"></span>'
MODEL = {'bonsai': ('Bonsai 2 9B', '2,6 GB'), 'bolt': ('Bolt E4B', '6,2 GB')}
def model(k, sub, right='', on=False, sel=None, badge='', extra='', tone=''):
    """Một hàng model. on: đang chọn. sel=None: chưa tải, không có nút chọn."""
    lead = radio(on) if sel is not None else icon('cpu', 16, style='margin-top:2px;color:var(--text-secondary)')
    return (f'<div style="display:flex;gap:12px;padding:12px;{"" if not on else "background:var(--accent-soft);"}">{lead}<div style="flex:1;min-width:0;display:flex;flex-direction:column;gap:4px">'
            f'<div style="display:flex;align-items:center;gap:8px;min-height:20px"><span style="font-weight:600">{MODEL[k][0]}</span>{badge}</div><span class="t-label num" style="color:var(--{tone or "text-secondary"})">{sub}</span>{extra}</div><div style="display:flex;align-items:center;gap:4px">{right}</div></div>')
def models(*r): return f'<div style="border-radius:var(--r-lg);box-shadow:inset 0 0 0 1px var(--border-subtle);overflow:hidden">{hr.join(r)}</div>'
more = lambda n: ibtn('ellipsis', f'Thao tác với {n}', sm=True)
M_USE = model('bonsai', 'Dùng khoảng 3,2 GB VRAM, 41 token/giây ở lần gần nhất', more('Bonsai 2 9B'), True, True, tag('Đang dùng', 'ok', 'check'))
M_GET2 = model('bolt', 'File 6,2 GB, dùng khoảng 3,3 GB VRAM và thêm RAM', btn('Tải 6,2 GB', ic='download'))
sw = lambda on: line('Dùng AI học tập', 'Khi tắt, mọi nút AI biến mất. Đọc, tìm và ghi chú vẫn đầy đủ.', switch(on, 'Dùng AI học tập'))
MACH = 'GTX 1650 Ti, 4 GB VRAM, 32 GB RAM. Cả hai model đều vừa máy này.'
PRIV = f'<div style="display:flex;align-items:center;gap:8px" class="t-label sec">{icon("cloud-off",14)}<span>Model tải từ huggingface.co. Sau đó AI chạy hoàn toàn trên máy bạn.</span></div>'
own = f'<div style="margin-left:-8px">{btn("Chọn file có sẵn trên máy (.gguf)", "ghost", "folder-open")}</div>'
def s_ai(rows, on=True, note=''):
    return sw(on) + (block('Model', models(*rows) + note + own, MACH) if on else '') + PRIV
S_AI = lambda: settings(1, s_ai([M_USE, M_GET2]))
S_NONE = lambda: settings(1, sw(True) + block('Chọn một model để bắt đầu', models(
    model('bonsai', 'Nhỏ và nhanh hơn. Dùng khoảng 3,2 GB VRAM', btn('Tải 2,6 GB', 'primary', 'download'), badge=tag('Nên dùng')),
    model('bolt', 'Dùng khoảng 3,3 GB VRAM và thêm RAM', btn('Tải 6,2 GB', ic='download'))) + own, MACH) + PRIV)
S_OFF = lambda: settings(1, s_ai([], False))

def mini(theme, t, on):
    w = f'<div class="z" data-theme="{theme}" style="flex:1;display:flex;background:var(--bg-surface)"><span style="width:26%;background:var(--bg-chrome);border-right:1px solid var(--border-subtle);padding:8px 6px;display:flex;flex-direction:column;gap:4px"><i style="height:3px;border-radius:2px;background:var(--text-tertiary);opacity:.5"></i><i style="height:3px;border-radius:2px;background:var(--accent)"></i><i style="height:3px;border-radius:2px;background:var(--text-tertiary);opacity:.5;width:70%"></i></span><span style="flex:1;padding:10px;display:flex;flex-direction:column;gap:5px"><i style="height:5px;width:60%;border-radius:2px;background:var(--text-primary)"></i><i style="height:3px;border-radius:2px;background:var(--text-secondary);opacity:.6"></i><i style="height:3px;width:80%;border-radius:2px;background:var(--text-secondary);opacity:.6"></i></span></div>'
    if theme == 'system': w = f'<div style="flex:1;display:flex">{mini("light","",None)}{mini("dark","",None)}</div>'
    if on is None: return w.replace('padding:10px;', 'padding:10px 6px;')
    return (f'<button role="radio" aria-checked="{"true" if on else "false"}" style="flex:1;display:flex;flex-direction:column;gap:6px"><span style="display:flex;height:72px;border-radius:var(--r-md);overflow:hidden;box-shadow:0 0 0 {"2px var(--accent)" if on else "1px var(--border-control)"}">{w}</span>'
            f'<span class="t-label" style="{"font-weight:500" if on else "color:var(--text-secondary)"}">{t}</span></button>')
def stepper(v): return f'<div style="display:inline-flex;align-items:center;gap:4px">{ibtn("minus","Nhỏ hơn",size=14)}<span class="num" style="width:44px;text-align:center">{v} px</span>{ibtn("plus","Lớn hơn",size=14)}</div>'
def pswatch(p, t, on): return f'<button role="radio" aria-checked="{"true" if on else "false"}" style="display:flex;align-items:center;gap:8px;height:32px;padding:0 12px 0 6px;border-radius:var(--r-md);box-shadow:inset 0 0 0 {"2px var(--accent)" if on else "1px var(--border-control)"};{"font-weight:500" if on else ""}"><span class="z-paper" data-paper="{p}" style="width:20px;height:22px;min-height:0;padding:0;border-radius:2px;font:600 12px/22px var(--font-read);text-align:center">a</span>{t}</button>'
def S_LOOK(theme='light'):
    i = {'light': 0, 'dark': 1}[theme]
    return settings(0, block('Theme', '<div role="radiogroup" aria-label="Theme" style="display:flex;gap:16px">' + ''.join(mini(k, t, n == i) for n, (k, t) in enumerate([('light', 'Sáng'), ('dark', 'Tối'), ('system', 'Theo Windows')])) + '</div>')
      + block('Màu trang PDF', f'<div role="radiogroup" aria-label="Màu trang PDF" style="display:flex;gap:8px">{pswatch("original","Gốc",i==0)}{pswatch("soft","Dịu",False)}{pswatch("dark","Tối",i==1)}</div>', 'Dùng cho PDF mở lần đầu. Đổi riêng từng PDF ngay khi đọc.')
      + block('Ghi chú', line('Cỡ chữ', '', stepper(16)) + line('Kiểu chữ', '', seg(['Không chân', 'Có chân']))
              + '<div style="border-radius:var(--r-lg);box-shadow:inset 0 0 0 1px var(--border-subtle);padding:14px 16px;font:400 16px/26px var(--font-ui)">Biết thêm <i class="v">Y</i> thì mình đoán <i class="v">X</i> sát hơn, nhưng <i class="v">Y</i> vẫn ngẫu nhiên.</div>'))
def path(p, st='', act='Đổi'): return f'<div style="display:flex;gap:8px;align-items:center"><div class="z-field {st}">{icon("folder",16)}<span class="ell" style="font:400 12px/16px var(--font-code);color:var(--text-primary)">{p}</span></div>{btn(act)}</div>'
def S_DATA(sync=False):
    a = block('Nơi lưu dữ liệu', path(r'C:\Users\Keishi\OneDrive\Zbook', 'is-error', 'Chọn nơi khác') + f'<span class="t-label" style="color:var(--danger)">OneDrive đang đồng bộ thư mục này, dữ liệu có thể hỏng. Hãy chọn thư mục khác.</span><div style="margin-left:-8px">{btn("Giữ nơi cũ", "ghost", "undo-2")}</div>' if sync else path(r'C:\Users\Keishi\AppData\Local\Zbook'),
              'Chữ đã nhận dạng, highlight và tiến độ. Ghi chú nằm trong thư mục của từng project.')
    b = (line('Highlight, tiến độ, đoạn đã diễn đạt', 'Tự sao lưu lúc 21:40 hôm nay', btn('Xuất bản sao', ic='file-down')) + line('Chỉ mục tìm kiếm', '48 MB. Dựng lại khi kết quả tìm bị thiếu hoặc sai', btn('Dựng lại', ic='rotate-cw')) + line('Model AI', '2,6 GB', btn('Quản lý', 'ghost'))
         + line('PDF gốc', 'Zbook không sao chép và không sửa file gốc.', ''))
    return settings(2, a + block('Đang lưu trên máy', f'<div style="display:flex;flex-direction:column;gap:6px">{b}</div>') + ('' if sync else block('Cập nhật', line('Zbook 0.1.0', 'Chỉ kiểm tra khi bạn bấm.', btn('Kiểm tra cập nhật')))))

# Trạng thái một hàng model
bar = lambda p: f'<div style="margin-top:2px">{progress(p)}</div>'
MS = {
 'ModelLoading': ('Đang tải', model('bonsai', '1,1/2,6 GB, 9 MB/giây, còn khoảng 3 phút', pau + stop, extra=bar(42), badge=tag('Đang tải 42%'))),
 'ModelPaused': ('Tạm dừng tải', model('bonsai', 'Đã tạm dừng ở 1,1/2,6 GB', btn('Tải tiếp', ic='play') + stop, extra=bar(42))),
 'ModelOffline': ('Mất mạng', model('bonsai', 'Mất mạng ở 1,1/2,6 GB. Có mạng lại sẽ tự tải tiếp.', stop, extra=bar(42), badge=tag('Mất mạng', 'warn', 'wifi-off'))),
 'ModelVerify': ('Kiểm tra file', model('bonsai', 'Đã tải xong, đang kiểm tra file', icon('loader-circle', 16, 'z-spin', 'color:var(--text-secondary)'), extra=bar(100))),
 'ModelBad': ('File tải về bị lỗi', model('bonsai', 'File tải về không khớp bản gốc nên chưa dùng.', btn('Tải lại', ic='rotate-cw'), badge=tag('File lỗi', 'bad', 'circle-alert'))),
 'ModelNoSpace': ('Không đủ chỗ trên đĩa', model('bolt', 'Cần 6,2 GB, ổ C: còn 4,1 GB.', btn('Lưu ở ổ khác', ic='folder-open'), badge=tag('Thiếu dung lượng', 'bad', 'hard-drive'))),
 'ModelStart': ('Đang khởi động', model('bonsai', 'Đang khởi động, câu hỏi của bạn vẫn được giữ', icon('loader-circle', 16, 'z-spin', 'color:var(--accent)'), True, True)),
 'ModelLowVram': ('Thiếu VRAM', model('bonsai', 'Thiếu VRAM nên chạy một phần bằng CPU. Sẽ chậm hơn.', more('Bonsai 2 9B'), True, True, tag('Chạy chậm', 'warn', 'gauge'), f'<span class="t-label sec">Đóng bớt ứng dụng dùng GPU rồi {"<a href=" + Q + "#" + Q + ">khởi động lại AI</a>"}.</span>')),
 'ModelCrash': ('AI hỏng liên tục', model('bonsai', 'Không chạy được sau 3 lần thử. Bài viết của bạn vẫn còn.', btn('Thử lại', ic='rotate-cw'), True, True, tag('AI đang tắt', 'bad', 'bot-off'), f'<span class="t-label"><a href="#">Mở nhật ký lỗi</a></span>')),
 'ModelWrong': ('File có sẵn không dùng được', col(f'<div style="border-radius:var(--r-md);overflow:hidden">{banner("“mistral-7b.gguf” chưa dùng được với Zbook. Hãy chọn file Bonsai 2 9B hoặc Bolt E4B.", "Chọn file khác", "danger")}</div>', gap=0, st='padding:12px')),
}

# ============ XUẤT ============
def main(pcontent, status, s=None, ov='', t2=True):
    return app(s or sidebar(foot=foot()), [pane(ptab() + (tab(GT) if t2 else ''), pcontent, status, True)], ov)
write('system/Progress', 'Tiến độ của project, sáng', 1440, 900, main(progress_view(), pstatus()))
write('system/ProgressDark', 'Tiến độ của project, tối', 1440, 900, main(progress_view(), pstatus()), theme='dark')
flash = 'Xét kết quả lần tung đầu tiên, ta có'
write('system/ProgressBeside', 'Bấm một đoạn còn vướng: PDF mở ở pane kia, đúng đoạn', 1440, 900, app(sidebar(GT, (GT,), foot=foot()), [
    pane(ptab(), progress_view(True, op=False), pstatus()),
    pane(tab(GT, active=True), well(paper_expectation(zoom=.9, hl=False, marks={'ex': f'<span class="sel">{flash}</span>'})), pdf_status(zoom=90), True)]))
z = sidebar(ocr=None, foot='<span>Sẵn sàng</span>').replace(f'Đã đọc {vn(READ)}/{vn(TOTAL)} trang', 'Chưa bắt đầu').replace(f'<span>{round(READ*100/TOTAL)}%</span>', f'<span>{vn(TOTAL)} trang</span>').replace(progress(READ*100/TOTAL), '')
z = re.sub(r'<span class="meta">\d+%</span>', '', z)
write('system/ProgressEmpty', 'Project chưa đọc trang nào', 1440, 900, main(progress_view(zero=True), pstatus(), z, t2=False))
pickbar = f'<div style="position:absolute;left:256px;right:0;bottom:44px;display:grid;place-items:center"><div class="z-float" role="toolbar" aria-label="Phần đang chọn" style="display:flex;align-items:center;gap:8px;padding:8px 8px 8px 16px"><span class="num" style="margin-right:12px">Đã chọn 3 chương, 120 trang</span>{btn("Hủy", "ghost")}{btn("Đánh dấu đã đọc", "primary")}</div></div>'
write('system/ProgressPick', 'Chọn phần đã đọc từ trước', 1440, 900, main(progress_view(zero=True, pick={c[0] for c in CH[:3]}), pstatus(), z, pickbar, False))
num = lambda v, l: f'<div style="width:96px">{field(v, ic=None, label=l)}</div>'
write('system/MarkRange', 'PDF không có mục lục: đánh dấu theo khoảng trang', 468, 284, f'<div style="height:100%;display:grid;place-items:center;background:var(--bg-sunken)"><div class="z-float z-dialog" role="dialog" aria-label="Đánh dấu trang"><span class="t-title">Đánh dấu trang của “{DT}”</span><div style="display:flex;align-items:center;gap:8px"><span class="sec">Từ trang</span>{num("1","Từ trang")}<span class="sec">đến</span>{num("24","Đến trang")}<span class="sec">trên 340</span></div><div style="margin-top:4px">{seg(["Đã đọc","Chưa đọc","Bỏ qua"])}</div><div class="acts">{btn("Hủy")}{btn("Đánh dấu 24 trang","primary")}</div></div></div>')
write('system/ProgressSaid', 'Danh sách đoạn đã diễn đạt', 1440, 900, main(progress_view(on=1), pstatus()))

def menu(items, style, head=''):
    b = ''.join('<hr>' if i is None else f'<button class="item {"is-on" if n == 0 else ""}" role="menuitem">{icon(i[0])}{i[1]}<span class="meta num">{i[2]}</span></button>' for n, i in enumerate(items))
    return f'<div class="z-float z-menu" role="menu" style="position:absolute;z-index:6;{style}">{head}{b}</div>'
write('system/MarkChapter', 'Đánh dấu tay cho một chương', 1440, 900, main(progress_view(hover='Phụ lục'), pstatus(),
    ov=menu([('book-open-check', 'Đánh dấu đã đọc', 'tr. 370-391'), ('circle-minus', 'Bỏ qua khỏi tiến độ', f'{SKIP} trang'), None, ('arrow-up-right', 'Mở chương', '')], 'left:704px;top:594px;width:256px')))
write('system/MarkSkipped', 'Sau khi bỏ qua Phụ lục và xác nhận xong một PDF', 1440, 900, main(progress_view(skip=True, done=True), pstatus(),
    sidebar(foot=foot()).replace(f'/{vn(TOTAL)} trang', f'/{vn(TOTAL-SKIP)} trang').replace('>40%<', f'>{round(168*100/(420-SKIP))}%<'),
    ov=f'<div style="position:absolute;left:256px;right:0;bottom:44px;display:grid;place-items:center">{toast("Đã bỏ qua 22 trang của Phụ lục", "Hoàn tác")}</div>'))
write('system/MarkPage', 'Sửa trạng thái ngay khi đang đọc', 1440, 900, app(sidebar(GT, (GT,), foot=foot()), [pane(tab(GT, active=True), well(paper_expectation(zoom=1.25)), pdf_status(zoom=125, read_on=True), True)],
    menu([('list-checks', 'Đánh dấu đã đọc tới đây', 'tr. 1-142'), ('book-open-check', 'Đánh dấu đã đọc chương 4', 'tr. 121-159'), None, ('undo-2', 'Trang này chưa đọc', ''), ('circle-minus', 'Bỏ qua trang này', ''), None, ('gauge', 'Xem tiến độ', '')], 'left:288px;bottom:32px;width:300px')))

pop = lambda x: f'<div style="position:absolute;z-index:6;left:8px;bottom:32px">{x}</div>'
bgp = lambda th='original': [pane(tab(GT, active=True), well(paper_expectation(th, zoom=1.25)), pdf_status(zoom=125), True)]
write('system/Jobs', 'Việc nền, mở từ góc dưới sidebar, sáng', 1440, 900, app(sidebar(GT, (GT,), foot=foot(on=True)), bgp(), pop(J_RUN())))
write('system/JobsDark', 'Việc nền, tối', 1440, 900, app(sidebar(GT, (GT,), foot=foot(on=True)), bgp('dark'), pop(J_RUN())), theme='dark')
FOOTS = {'JobIdle': ('Sẵn sàng', ''), 'JobAi': ('Tạm nghỉ khi AI trả lời', None), 'JobPaused': ('Đã tạm dừng', icon('pause', 14)), 'JobErrors': ('3 trang chưa nhận dạng được', icon('triangle-alert', 14)), 'JobErrorPages': ('3 trang chưa nhận dạng được', icon('triangle-alert', 14)),
         'JobIndex': ('Đang dựng chỉ mục', ring(42)), 'JobDisk': ('Ổ đĩa đầy', icon('hard-drive', 14)), 'JobOffline': ('Đang nhận dạng chữ', None)}
TONE = {'JobErrors': 'warning', 'JobErrorPages': 'warning', 'JobDisk': 'danger'}
for k, (t, x) in J.items():
    write(f'system/{k}', t, 376, 264, f'<div style="height:100%;display:flex;flex-direction:column;justify-content:flex-end;gap:6px;background:var(--bg-chrome)"><div style="padding:0 8px">{x}</div><div style="height:26px;display:flex;align-items:center;padding:0 12px;border-top:1px solid var(--border-subtle);font:400 11px/16px var(--font-ui);color:var(--text-tertiary)">{foot(*FOOTS[k], True, TONE.get(k,""))}</div></div>')

def setw(name, title, body, theme='light'): write(f'system/{name}', title, 1440, 900, app(sidebar(GT, (GT,), foot=foot()), bgp('dark' if theme == 'dark' else 'original'), over(body)), theme=theme)
setw('SetAi', 'Cài đặt AI, đã có model, sáng', S_AI()); setw('SetAiDark', 'Cài đặt AI, tối', S_AI(), 'dark')
setw('SetLook', 'Cài đặt giao diện', S_LOOK()); setw('SetData', 'Cài đặt dữ liệu', S_DATA())
plain = lambda n, t, b: write(f'system/{n}', t, 848, 648, f'<div style="height:100%;display:grid;place-items:center;background:var(--bg-sunken)">{b}</div>')
plain('SetAiNone', 'Lần đầu, chưa có model', S_NONE()); plain('SetAiOff', 'Đã tắt AI', S_OFF()); plain('SetDataSync', 'Chọn nhầm thư mục đồng bộ', S_DATA(True))
for k, (t, x) in MS.items():
    write(f'system/{k}', t, 600, 128, f'<div style="height:100%;display:flex;flex-direction:column;justify-content:center;padding:0 16px;background:var(--bg-raised)">{models(x)}</div>')

R = lambda *n: [f'system/{x}' for x in n]
ROWS = [('Tiến độ đọc trong project', R('Progress', 'ProgressDark', 'ProgressBeside', 'ProgressSaid', 'ProgressEmpty', 'ProgressPick')), ('Sửa tiến độ bằng tay', R('MarkPage', 'MarkChapter', 'MarkSkipped', 'MarkRange')),
        ('Việc nền', R('Jobs', 'JobsDark')), ('Trạng thái việc nền', R(*J)), ('Cài đặt', R('SetAi', 'SetAiDark', 'SetLook', 'SetData')), ('Chưa có model, tắt AI, thư mục đồng bộ', R('SetAiNone', 'SetAiOff', 'SetDataSync')),
        ('Tải model', R('ModelLoading', 'ModelPaused', 'ModelOffline', 'ModelVerify', 'ModelBad', 'ModelNoSpace')), ('Model khi chạy và file có sẵn', R('ModelStart', 'ModelLowVram', 'ModelCrash', 'ModelWrong'))]
layout('system', ROWS)
if __name__ == '__main__': print(' '.join(p for _, r in ROWS for p in r))
