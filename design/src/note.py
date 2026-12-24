import sys, os; sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import zb
from zb import *
GT, KV, BT, PP, DT = 'Giáo trình Xác suất', 'Kỳ vọng có điều kiện', 'Bài tập có lời giải', 'Các phân phối hay gặp', 'Đề thi các năm (scan)'
Q = chr(34)
# ---------- mảnh ghi chú ----------
CSS = '''
.z .n-hash{position:absolute;right:100%;margin-right:7px;top:0;font-family:var(--font-code);font-size:12px;font-weight:400;color:var(--text-tertiary);letter-spacing:0}
.z .n-md{font:400 13px/1 var(--font-code);color:var(--text-tertiary);font-style:normal}
.z .n-ui{font:400 13px/20px var(--font-ui);color:var(--text-primary);font-style:normal;text-align:left}
.z .n-at{position:relative;display:inline-block;width:0;height:1em;vertical-align:baseline}
.z .n-eq{display:flex;justify-content:center;margin:0 0 12px;padding:6px 0;font:400 18px/32px var(--font-read);border-radius:4px}
.z .n-on{background:var(--accent-soft);border-radius:4px;box-shadow:0 0 0 3px var(--accent-soft)}
.z .n-pre{margin:0 0 12px;padding:10px 14px;background:var(--bg-sunken);border-radius:6px;font:400 14px/22px var(--font-code);white-space:pre;overflow:hidden}
.z .n-ins{position:relative;height:2px;margin:-7px 0 5px;background:var(--accent);border-radius:1px}
.z .n-ins::before{content:"";position:absolute;left:-4px;top:-3px;width:8px;height:8px;border-radius:50%;background:var(--accent)}
.z .n-ins span{position:absolute;right:0;top:-11px;display:inline-flex;align-items:center;gap:5px;height:24px;padding:0 10px;border-radius:6px;background:var(--accent);color:var(--accent-on);font:500 12px/16px var(--font-ui)}
.z .n-flash{background:var(--accent-soft);box-shadow:0 0 0 2px var(--accent);border-radius:2px;box-decoration-break:clone;-webkit-box-decoration-break:clone}
.z .n-flashrow{background:var(--accent-soft);box-shadow:0 0 0 3px var(--accent);border-radius:2px}
.z .n-ai{margin:0 0 12px;padding:10px 14px 12px;border-radius:8px;background:var(--bg-sunken);font:400 14px/22px var(--font-ui);color:var(--text-secondary)}
.z .n-ai .cap{display:flex;align-items:center;gap:6px;margin-bottom:6px;font:500 12px/16px var(--font-ui);color:var(--text-secondary)}
.z .n-task{display:flex;gap:10px;align-items:flex-start;margin-bottom:4px}
.z .n-task .z-check{margin-top:5px}
.z .n-comp{text-decoration:underline;text-decoration-thickness:1px;text-underline-offset:3px}
.z .n-sel{background:#3B5BCC40;padding:3px 0} [data-theme="dark"] .n-sel{background:#8FA6F552}
.z .hl.n-flash{background:var(--hl-yellow)}
.z .z-caret.n-hintcaret{margin-right:3px}
.z .n-region{position:absolute;border:1.5px solid var(--accent);background:var(--accent-soft);border-radius:2px}
'''
CARET = '<span class="z-caret"></span>'
HCARET = '<span class="z-caret n-hintcaret"></span>'
HINT = '<span class="hint">Viết lại bằng lời của bạn</span>'
def V(x): return f'<i class="v">{x}</i>'
def h(n, t, on=False): return f'<h{n}>{f"<span class={Q}n-hash{Q}>{chr(35)*n}</span>" if on else ""}{t}</h{n}>'
def p(t, st=''): return f'<p{f" style={Q}{st}{Q}" if st else ""}>{t}</p>'
def quote(t, src=None, broken=False, extra='', cls=''): return f'<blockquote class="{cls}">{t} {chip(src, broken=broken) if src else ""}{extra}</blockquote>'
def task(t, on=False): return f'<div class="n-task">{check(on)}<span class="{"sec" if on else ""}">{t}</span></div>'
def ul(*x): return '<ul>' + ''.join(f'<li>{i}</li>' for i in x) + '</ul>'
def at(b, st):
    b = b.replace('<div', '<span').replace('</div>', '</span>')  # thẻ div trong p làm vỡ dòng
    return f'<span class="n-at"><span class="n-ui" style="position:absolute;z-index:6;{st}">{b}</span></span>'
def N(*b, pad=''): return f'<div class="z-note" style="{pad}">{"".join(b)}</div>'
def words(html_): return len(re.sub(r'<[^>]+>', ' ', re.sub(r'<svg.*?</svg>|<button.*?</button>|<span class="(?:hint|n-hash|n-ui|n-md)".*?</span>|<div class="n-ins">.*?</div>', '', html_, flags=re.S)).split())
def status(html_, state='Đã lưu', check_=False, tone=''):
    """Thanh dưới. check_: con trỏ đang ở đoạn nằm dưới một trích dẫn thì hiện Kiểm tra ý hiểu, không chen vào dòng chữ."""
    mid = f'<button class="z-btn ghost" style="height:22px;font:500 11px/16px var(--font-ui);color:var(--accent);padding:0 6px">{icon("message-square-check",14)}Kiểm tra ý hiểu<span class="ter" style="font-weight:400">Ctrl Enter</span></button>' if check_ else ''
    return f'<div class="z-status"><span style="{tone}">{state}</span><div class="grp" style="gap:10px;padding-right:6px">{mid}<span>{words(html_)} từ</span></div></div>'
def npane(note, name=KV, focused=True, flex=45, state='Đã lưu', check_=False, tabs='', top='', tone='', overlay=''):
    return pane(tab(name, 'note', True) + tabs, (f'<div style="display:flex;flex-direction:column;height:100%">{top}<div style="flex:1;min-height:0;overflow:hidden;position:relative">{note}</div></div>' if top else note), status(note, state, check_, tone), focused, flex, overlay)
def gpane(marks=None, zoom=1, focused=False, flex=55, paper='original', overlay='', hl=True, page=142):
    return pane(tab(GT, active=True) + tab(BT, preview=True), well(paper_expectation(paper, zoom=zoom, marks=marks, hl=hl)), pdf_status(page=page, zoom=round(zoom*100)), focused, flex, overlay)
mark = quote_mark
RV = 'kỳ vọng có điều kiện E[<i>X</i> | <i>Y</i>] là một biến ngẫu nhiên, nhận giá trị E[<i>X</i> | <i>Y</i> = <i>y</i>] khi <i>Y</i> = <i>y</i>'
THM = 'Nếu E|X| &lt; ∞ thì E[E[X | Y]] = E[X].'
thm = lambda cls='', pre='', mk='': f'<strong>Định lý 4.5</strong> (Kỳ vọng toàn phần). {mk}{pre}<em class="{cls}">{THM}</em>'
rv = lambda cls='hl', mk='', pre='': f'{mk}{pre}<span class="{cls}">{RV}</span>'
QRV = 'Kỳ vọng có điều kiện E[X&nbsp;|&nbsp;Y] là một biến ngẫu nhiên, nhận giá trị <span style="white-space:nowrap">E[X | Y = y]</span> khi Y&nbsp;=&nbsp;y.'
QTHM = 'Nếu E|X| &lt; ∞ thì E[E[X | Y]] = E[X].'
SRC = GT + ' · 142'
B0 = h(1, 'Kỳ vọng có điều kiện') + p(f'Ý chính: biết thêm {V("Y")} thì mình đoán {V("X")} sát hơn.')
B1 = quote(QRV, SRC) + p(f'Khi biết {V("Y")} thì mình tính trung bình {V("X")} trong nhóm đó. {V("Y")} chưa biết trước nên kết quả cũng thay đổi theo {V("Y")}.')
TODO = h(2, 'Còn phải làm') + task('Đọc lại ví dụ 4.6', True) + task('Làm bài 5.1 và 5.2')
def W(path, title, w, hh, body, **k): write('note/' + path, title, w, hh, body, helmet=CSS, **k)
def crop(path, title, note, w=640, hh=560, **k): W(path, title, w, hh, f'<div style="display:flex;height:100%">{npane(note, flex=1, **k)}</div>')

# ---------- 1. Soạn thảo cạnh tài liệu ----------
def beside(paper='original', zoom=1, w=(55, 45), side=True, short=False):
    n = N(B0, B1, h(2, 'Kỳ vọng toàn phần'), quote(QTHM, SRC),
          p(f'Lấy trung bình trong từng nhóm {V("Y")}, rồi lấy trung bình các nhóm theo xác suất của nhóm, thì ra trung bình chung của {V("X")}.{CARET}'), TODO, pad='padding:20px 24px' if short else '')
    left = gpane({'rv': rv(mk=mark(zoom=zoom)), 'thm': thm(mk=mark(zoom=zoom))}, zoom, False, w[0], paper)
    return app(sidebar(KV, (GT,)), [left, npane(n, flex=w[1], check_=True)])
W('Beside', 'Ghi chú cạnh PDF, sáng', 1440, 900, beside())
W('BesideDark', 'Ghi chú cạnh PDF, tối', 1440, 900, beside('dark'), theme='dark')
W('Narrow', 'Cửa sổ 1100×700', 1100, 700, beside(zoom=.66, w=(50, 50), short=True))
def node(x, y, t, c='var(--paper-text)'): return f'<text x="{x}" y="{y}" fill="{c}" font-size="13" font-family="Inter,sans-serif" text-anchor="middle" dominant-baseline="central">{t}</text>'
def ln(a, b, c, d): return f'<line x1="{a}" y1="{b}" x2="{c}" y2="{d}" stroke="var(--border-control)" stroke-width="1.2"></line>'
TREE = ('<svg width="380" height="132" viewBox="0 0 380 132" role="img" aria-label="Cây xác suất khi tung đồng xu hai lần">' +
        ln(56,66,160,34)+ln(56,66,160,98)+ln(196,34,290,16)+ln(196,34,290,50)+ln(196,98,290,82)+ln(196,98,290,116) +
        node(34,66,'Tung')+node(178,34,'Sấp')+node(178,98,'Ngửa')+node(314,16,'SS')+node(314,50,'SN')+node(314,82,'NS')+node(314,116,'NN') +
        ''.join(node(356,y,'1/4','var(--paper-text-2)') for y in (16,50,82,116)) + node(104,40,'1/2','var(--paper-text-2)') + node(104,94,'1/2','var(--paper-text-2)') + '</svg>')
BIN = f'P({V("X")} = {V("k")}) = <span style="display:inline-flex;align-items:center;margin:0 4px"><span style="font-size:30px;font-weight:300">(</span><span style="display:inline-flex;flex-direction:column;font-size:13px;line-height:15px;text-align:center">{V("n")}{V("k")}</span><span style="font-size:30px;font-weight:300">)</span></span> {V("p")}<sup style="font-size:.65em;line-height:0"><i>k</i></sup> (1 − {V("p")})<sup style="font-size:.65em;line-height:0"><i>n − k</i></sup>'
solo = N(h(1, PP), p('Gom các phân phối theo câu hỏi mà nó trả lời, để lúc làm bài biết chọn cái nào.'),
    h(2, 'Nhị thức'), quote('Số lần thành công trong n phép thử độc lập, mỗi phép thử có cùng xác suất p.', GT + ' · 96'),
    f'<div class="n-eq"><span>{BIN}</span></div>', p('Nhận ra bằng ba dấu hiệu:'), ul('biết trước số lần thử <i class="v">n</i>', f'các lần thử <strong>độc lập</strong>{CARET}', 'xác suất không đổi giữa các lần'),
    f'<div data-paper="original" class="z-paper" style="width:auto;min-height:0;padding:16px;margin:0 0 12px;border-radius:6px;display:flex;justify-content:center">{TREE}</div>',
    h(2, 'Poisson'), p('Đếm số lần xảy ra trong một khoảng thời gian khi không biết trước số lần thử.'),
    '<div class="n-pre">from math import exp, factorial\nexp(-2) * 2**3 / factorial(3)</div>')
W('Write', 'Chỉ có ghi chú: công thức, danh sách, ảnh, code', 1440, 900, app(sidebar(PP, (PP,)), [npane(solo, PP, tabs=tab(KV, 'note'))]))

# ---------- 2. Gõ và định dạng ----------
def srow(name, a, b, sub='', hh=''):
    return f'<div style="display:grid;grid-template-columns:150px 1fr 1fr;gap:32px;padding:18px 0;border-bottom:1px solid var(--border-subtle);{hh}"><div><div style="font-weight:500">{name}</div><div class="t-label ter" style="margin-top:2px">{sub}</div></div><div class="z-note" style="padding:0;margin:0">{a}</div><div class="z-note" style="padding:0;margin:0">{b}</div></div>'
def pop(b, w=268): return f'<div class="z-float" style="width:{w}px;padding:8px;display:flex;flex-direction:column;gap:6px">{b}</div>'
md = lambda s: f'<span class="n-md">{s}</span>'
z0 = 'style="margin:0"'
fml = lambda on: f'<span class="{"n-on" if on else ""}" style="font-family:var(--font-read);white-space:nowrap">E[<i>X</i>] = ∑ <i>x</i> · P(<i>X</i> = <i>x</i>)</span>'
syn = (f'<div style="padding:32px 40px 0 40px"><div style="display:grid;grid-template-columns:150px 1fr 1fr;gap:32px;padding-bottom:10px;border-bottom:1px solid var(--border-subtle)" class="t-label-on sec"><span></span><span>Con trỏ ở chỗ khác</span><span>Con trỏ ở trong cụm</span></div>'
    + srow('Tiêu đề', f'<h2 {z0}>Kỳ vọng toàn phần</h2>', f'<h2 {z0}><span class="n-hash">##</span>Kỳ vọng{CARET} toàn phần</h2>', 'Dấu nằm ở lề, chữ đứng yên')
    + srow('Đậm, nghiêng, code', f'<p {z0}>Hai lần tung <strong>độc lập</strong> với nhau.</p>', f'<p {z0}>Hai lần tung {md("**")}<strong>độc{CARET} lập</strong>{md("**")} với nhau.</p>', 'Chỉ cụm này hiện dấu')
    + srow('Liên kết', f'<p {z0}>Xem thêm <a>bảng tra Poisson</a> ở cuối.</p>', f'<p {z0}>Xem thêm {at(pop(f"<div style={Q}display:flex;gap:6px{Q}><div style={Q}flex:1;min-width:0;display:block{Q}>{field("vi.wikipedia.org/wiki/Poisson", "", "link-2", label="Địa chỉ liên kết")}</div>{ibtn("external-link","Mở liên kết")}</div>", 296), "top:26px;left:0")}<a class="n-on">bảng tra{CARET} Poisson</a> ở cuối.</p>', 'Địa chỉ sửa ở ô nổi', 'height:122px')
    + srow('Công thức', f'<p {z0}>Trung bình là {fml(0)}.</p>', f'<p {z0}>Trung bình là {at(pop(f"<div class={Q}z-area{Q} style={Q}font:400 13px/20px var(--font-code){Q}>E[X] = \\sum x \\cdot P(X = x){CARET}</div>"), "top:28px;left:0")}{fml(1)}.</p>', 'Công thức vẽ lại khi gõ', 'height:122px')
    + srow('Đang gõ tiếng Việt', f'<p {z0}>Biến ngẫu nhiên <strong>rời rạc</strong></p>', f'<p {z0}>Biến ngẫu nhiên {md("**")}<strong>rời <span class="n-comp">rạ</span>{CARET}</strong>{md("**")}</p>', 'Ghép dấu xong mới định dạng lại').replace('border-bottom:1px solid var(--border-subtle);"', '"', 1) + '</div>')
W('Syntax', 'Ký hiệu markdown chỉ hiện ở cụm có con trỏ', 1040, 640, syn)
def menu(on=0):
    it = [('heading-1','Tiêu đề 1','#'),('heading-2','Tiêu đề 2','##'),('heading-3','Tiêu đề 3','###'),('list','Danh sách','-'),('square-check','Việc cần làm','[ ]'),('text-quote','Trích dẫn','&gt;'),('code','Code','```'),('sigma','Công thức','$$')]
    return '<div class="z-float z-menu" role="menu" style="width:232px;display:block">' + ''.join(f'<button role="menuitem" class="item {"is-on" if i==on else ""}">{icon(a,16,"sec")}{b}<span class="meta" style="font-family:var(--font-code)">{c}</span></button>' for i, (a, b, c) in enumerate(it)) + '</div>'
crop('Slash', 'Gõ / ở đầu dòng', N(B0, B1, p(f'/{CARET}{at(menu(1), "top:24px;left:-6px")}')), hh=620)
fmt = '<div class="z-float z-selbar" role="toolbar" aria-label="Định dạng chữ đang chọn">' + ''.join(ibtn(i, l) for i, l in [('bold','Đậm (Ctrl B)'),('italic','Nghiêng (Ctrl I)'),('strikethrough','Gạch ngang'),('code','Code (Ctrl E)'),('link-2','Liên kết (Ctrl K)'),('sigma','Công thức (Ctrl M)')]) + '</div>'
crop('Format', 'Bôi đen trong ghi chú', N(B0, quote(QRV, SRC), p(f'Khi biết {V("Y")} thì mình tính {at(fmt, "bottom:22px;left:0")}<span class="n-sel">trung bình {V("X")} trong nhóm đó</span>. {V("Y")} chưa biết trước nên kết quả cũng thay đổi theo {V("Y")}.'), TODO), hh=620)
def fedit(src, msg=''): return f'<div style="position:relative"><div class="z-float" style="position:absolute;z-index:6;left:0;right:0;top:-6px;padding:8px;display:flex;flex-direction:column;gap:6px"><div class="z-area {"is-error" if msg else ""}" style="font:400 14px/22px var(--font-code);box-shadow:inset 0 0 0 2px var(--{"danger" if msg else "accent"})">{src}{CARET}</div>{f"<div class={Q}n-ui{Q} style={Q}display:flex;align-items:center;gap:6px;padding:0 2px;font-size:12px{Q}>{icon("circle-alert",14,style="color:var(--danger)")}{msg}</div>" if msg else ""}</div></div>'
f0 = h(1, PP) + h(2, 'Nhị thức') + quote('Số lần thành công trong n phép thử độc lập, mỗi phép thử có cùng xác suất p.', GT + ' · 96')
f1 = p('Nhận ra bằng ba dấu hiệu:') + ul('biết trước số lần thử <i class="v">n</i>', 'các lần thử <strong>độc lập</strong>', 'xác suất không đổi giữa các lần')
crop('Formula', 'Sửa công thức, hình vẽ cập nhật theo từng phím', N(f0, f'<div class="n-eq n-on"><span>{BIN}</span></div>', fedit('P(X = k) = \\binom{n}{k} p^k (1 - p)^{n - k}'), f1), name=PP, hh=620)
crop('FormulaError', 'Công thức gõ dở: giữ hình vẽ gần nhất', N(f0, f'<div class="n-eq" style="opacity:.5"><span>{BIN}</span></div>', fedit('P(X = k) = \\binom{n}{k} p^k (1 - p)^{n - k', 'Thiếu dấu } ở cuối. Đang hiện công thức trước đó.'), f1), name=PP, hh=620)

# ---------- 3. Trích ----------
sb = selbar().replace('z-btn ghost ', 'z-btn ghost is-hover ', 1)
sbar = at(sb, 'bottom:22px;left:-240px')
n0 = N(B0, B1, h(2, 'Kỳ vọng toàn phần'), p('Muốn tính trung bình chung thì chia theo nhóm trước.'), TODO)
def two(l, r, over='', sel=GT): return app(sidebar(sel, (GT, KV)), [l, r], over)
W('Quote1', '1. Bôi đen: bấm Trích, hoặc kéo thẳng đoạn chọn', 1440, 900, two(gpane({'rv': rv(mk=mark()), 'thm': thm('sel', sbar)}, focused=True), npane(n0, focused=False)))
gq = f'<div class="z-ghost" style="left:972px;top:398px;max-width:256px">{icon("quote",16,"k-pdf")}<span class="ell">Nếu E|X| &lt; ∞ thì E[E[X | Y]] = E[X].</span><span class="ter t-small">tr. 142</span></div>'
ins = f'<div class="n-ins"><span>{icon("quote",12)}Trích vào ghi chú</span></div>'
n1 = N(B0, B1, h(2, 'Kỳ vọng toàn phần'), p('Muốn tính trung bình chung thì chia theo nhóm trước.'), ins, TODO)
W('Quote2', '2. Đang kéo: vạch chèn bám khe giữa hai đoạn', 1440, 900, two(gpane({'rv': rv(mk=mark()), 'thm': thm('sel')}, focused=True), npane(n1, focused=False), gq + pointer(962, 390)))
n2 = N(B0, B1, h(2, 'Kỳ vọng toàn phần'), p('Muốn tính trung bình chung thì chia theo nhóm trước.'), quote(QTHM, SRC), p(HCARET + HINT), TODO)
W('Quote3', '3. Thả: con trỏ chờ sẵn dưới trích dẫn', 1440, 900, two(gpane({'rv': rv(mk=mark()), 'thm': thm(mk=mark())}), npane(n2), sel=KV))
zb.NOTES.append(GT)
sd = sidebar(GT, ()).replace(f'<button class="z-row is-selected">{kind_icon("note")}', f'<button class="z-row">{kind_icon("note")}')
zb.NOTES.pop()
tst = f'<div style="position:absolute;left:0;right:0;bottom:44px;display:flex;justify-content:center;z-index:6">{toast("Đã trích vào ghi chú Giáo trình Xác suất", "Mở")}</div>'
W('QuoteNoNote', 'Chưa mở ghi chú nào: trích vào ghi chú kèm, vẫn ở trang đang đọc', 1440, 900, app(sd, [pane(tab(GT, active=True) + tab(BT, preview=True), well(paper_expectation(zoom=1.2, marks={'rv': rv(mk=mark()), 'thm': thm(mk=mark())})), pdf_status(zoom=120), True, overlay=tst)]))

# ---------- 4. Đi lại ----------
nj = N(B0, B1.replace('class="z-chip', 'style="box-shadow:0 0 0 2px var(--accent)" class="z-chip', 1), h(2, 'Kỳ vọng toàn phần'), quote(QTHM, SRC), p(f'Lấy trung bình trong từng nhóm {V("Y")}, rồi lấy trung bình các nhóm theo xác suất của nhóm.'), TODO)
back = f'<div style="position:absolute;right:20px;bottom:42px;z-index:4"><button class="z-btn z-float" style="border-radius:14px">{icon("arrow-left",14)}Quay lại tr. 96<span class="ter" style="font-weight:400;font-size:11px">Alt ←</span></button></div>'
W('Jump', 'Bấm nguồn trong ghi chú: PDF về đúng đoạn, viền sáng 1,2 giây', 1440, 900, two(gpane({'rv': rv('hl n-flash', mark()), 'thm': thm(mk=mark())}, overlay=back), npane(nj, focused=True), pointer(1320, 230), sel=KV))
nb = N(B0, B1.replace('<blockquote class="">', '<blockquote class="n-flashrow">', 1), h(2, 'Kỳ vọng toàn phần'), quote(QTHM, SRC), p(f'Lấy trung bình trong từng nhóm {V("Y")}, rồi lấy trung bình các nhóm theo xác suất của nhóm.'), TODO)
W('Backlink', 'Bấm dấu ở lề trang: ghi chú về đúng dòng', 1440, 900, two(gpane({'rv': rv('hl', mark(True)), 'thm': thm(mk=mark())}, focused=True), npane(nb, focused=False), pointer(318, 346)))

# ---------- 5. Chữ từ AI, bản quét ----------
ai = (f'<div class="n-ai"><div class="cap">{icon("book-a",14)}Từ AI, Giải nghĩa<span style="flex:1"></span>{ibtn("trash-2","Xóa khối này",sm=True,size=14)}</div>'
      f'Biến ngẫu nhiên là một quy tắc gán cho mỗi kết quả của phép thử một con số. Ở đây E[X | Y] cũng vậy: biết Y rồi mới biết nó bằng bao nhiêu. {chip(SRC)}</div>')
crop('FromAI', 'Chép từ thẻ AI: khối riêng, kèm lời mời viết lại', N(B0, quote(QRV, SRC), ai, p(HCARET + HINT), TODO), hh=620)
def scan(body, page): return scan_page(f'<div style="display:flex;justify-content:space-between;margin-bottom:22px;font-size:13px;line-height:19px"><span>Bộ môn Toán ứng dụng</span><span style="text-align:right">Đề số 3<br>Thời gian: 90 phút</span></div>{body}', extra=page_tag(tag('Đang nhận dạng trang này', '', 'scan-text')))
ex1 = 'Một hộp có 5 bi đỏ và 3 bi xanh. Lấy lần lượt hai bi không hoàn lại.'
sb1 = f'<h2>Đề số 4</h2><p><strong>Câu 1.</strong> <span class="hl">{ex1}</span> Gọi <i>X</i> là số bi đỏ lấy được. Tính E[<i>X</i>].</p><p><strong>Câu 2.</strong> Cho <i>X</i> có phân phối đều trên {{1, 2, 3, 4}}. Tính E[<i>X</i>] và phương sai của <i>X</i>.</p>'
noc = N(h(1, 'Câu hỏi chưa rõ'), quote('Một hộp có 5 bi đỏ và 3 bi xanh. Lấy lần lượt hai bi khôrg hoàn 1ại.', DT + ' · 12', extra=' ' + tag('OCR mờ', 'warn', 'scan-text')), p(f'Lần lấy thứ hai phụ thuộc lần đầu, nên chưa chắc nhân xác suất được.{CARET}'), h(2, 'Cần hỏi lại'), task('Không hoàn lại thì có dùng nhị thức được không?'))
crop('FromOcr', 'Trích từ bản quét mờ: rê vào nhãn thì nhắc so lại với trang gốc', noc.replace('</blockquote>', at('<span class="z-tip">Chữ nhận dạng có thể sai, nên so lại với trang 12</span>', 'top:24px;left:-70px') + '</blockquote>', 1), name='Câu hỏi chưa rõ', hh=460)
wait = f'<div class="z-tip" style="white-space:nowrap">{icon("scan-text",14)}Trang này đang được nhận dạng chữ</div>'
sb2 = f'<h2 style="text-align:center;margin-bottom:20px">Đề thi cuối kỳ. Môn Xác suất</h2><p><span class="n-region" style="left:62px;top:167px;width:488px;height:50px"></span>{at(wait, "top:62px;left:120px")}<strong>Câu 1.</strong> Gieo hai con xúc xắc cân đối. Gọi <i>S</i> là tổng số chấm. Tính E[<i>S</i>].</p><p style="margin-top:12px"><strong>Câu 2.</strong> Thời gian chờ xe buýt có phân phối đều từ 0 đến 15 phút. Tính xác suất phải chờ quá 10 phút.</p>'
W('PageOcr', 'Bôi đen ở trang chưa có chữ: báo chờ, trang được ưu tiên', 1440, 900, app(sidebar(DT, ('Câu hỏi chưa rõ',), ocr=128), [
    pane(tab(DT, active=True), well(scan(sb2, 133), readmap=False), pdf_status(133, 340, 100), True, 55), npane(noc.replace(CARET, ''), 'Câu hỏi chưa rõ', False)], pointer(822, 234)))

# ---------- 6. Mới và sự cố ----------
W('New', 'Ghi chú mới: con trỏ ở tiêu đề', 640, 420, f'<div style="display:flex;height:100%">{pane(tab("Ghi chú mới", "note", True), N(f"<h1>{HCARET}<span class={Q}hint{Q}>Tiêu đề</span></h1>", p("<span class=" + Q + "hint" + Q + ">Viết ở đây, gõ / để chèn, hoặc kéo một đoạn từ PDF sang</span>")), status("", "Chưa có nội dung"), True)}</div>')
crop('Reload', 'File đổi ở app khác, bên này chưa sửa: tự nạp', N(B0, B1, TODO), hh=460, state='Đã nạp bản mới lúc 15:04')
crop('SaveFail', 'Không ghi được file', N(B0, B1.replace('.</p>', f'.{CARET}</p>'), TODO), hh=460, state='Chưa lưu được', tone='color:var(--danger);font-weight:500',
     top=f'<div class="z-banner danger">{icon("circle-alert",16,style="color:var(--danger)")}<span style="flex:1"><strong style="font-weight:600">Chưa lưu được.</strong> Ổ đĩa đầy. Nội dung vẫn giữ trong Zbook.</span>{btn("Thử lại","ghost")}{btn("Lưu nơi khác")}</div>')
lost = f'<button class="z-btn ghost" style="height:20px;padding:0 6px;font:500 12px/16px var(--font-ui);color:var(--accent);vertical-align:middle">{icon("file-search",12)}Tìm lại</button>'
crop('SourceLost', 'PDF nguồn đã bị gỡ: chữ trích còn nguyên', N(h(1, 'Luật số lớn'), quote('Trung bình mẫu hội tụ theo xác suất về kỳ vọng khi cỡ mẫu tăng.', 'Thống kê ứng dụng · 58', True, ' ' + lost), p('Lấy mẫu càng nhiều thì trung bình mẫu càng khó lệch xa trung bình thật.'), p(f'Khác với định lý giới hạn trung tâm: luật này chưa nói gì về hình dạng phân phối.{CARET}')), name='Luật số lớn', hh=460)
def ver(t, when, body, primary): return (f'<section style="flex:1 1 0;min-width:0;display:flex;flex-direction:column;border-radius:8px;box-shadow:inset 0 0 0 1px var(--border-subtle)"><div style="display:flex;align-items:center;gap:8px;padding:12px 12px 12px 16px;border-bottom:1px solid var(--border-subtle)"><div style="flex:1"><div style="font-weight:600">{t}</div><div class="t-label ter">{when}</div></div>{btn("Dùng bản này", "")}</div>'
    f'<div class="z-note" style="padding:16px;margin:0;font-size:15px;line-height:24px">{body}</div></section>')
same = p('… <span class="sec">2 đoạn giống nhau</span>')
diff = lambda t: f'<p class="n-flashrow" style="background:var(--warning-soft);box-shadow:0 0 0 6px var(--warning-soft);margin:0 6px 18px">{t}</p>'
conf = (f'<div style="padding:28px 32px;max-width:960px;margin:0 auto;display:flex;flex-direction:column;gap:20px"><div><h1 class="t-title" style="margin:0 0 4px;font-size:20px;line-height:28px">Dùng bản nào?</h1><div class="sec">Ghi chú này vừa được sửa ở cả Zbook và một app khác. Chưa bản nào bị ghi đè.</div></div>'
    f'<div style="display:flex;gap:16px">{ver("Bản trong Zbook", "Sửa lúc 15:02", same + diff(f"Khi biết {V("Y")} thì mình tính trung bình {V("X")} trong nhóm đó. {V("Y")} chưa biết trước nên kết quả cũng thay đổi theo {V("Y")}.") + p(chr(8230) + " <span class=" + Q + "sec" + Q + ">3 đoạn giống nhau</span>"), True)}{ver("Bản từ app khác", "Sửa lúc 15:04", same + diff(f"Khi biết {V("Y")} thì chỉ tính trung bình {V("X")} trong nhóm đó.") + p(chr(8230) + " <span class=" + Q + "sec" + Q + ">3 đoạn giống nhau</span>"), False)}</div>'
    f'<div style="display:flex;align-items:center;gap:12px">{btn("Giữ cả hai thành hai ghi chú", "primary", "copy")}<span class="ter">Bản từ app khác được lưu thành “Kỳ vọng có điều kiện (2)”</span></div></div>')
W('Conflict', 'Hai nơi cùng sửa', 1440, 900, app(sidebar(KV, (KV,)), [pane(tab(KV, 'note', True), conf, '<div class="z-status"><span style="color:var(--warning);font-weight:500">Tạm dừng lưu</span></div>', True)]))

if os.path.exists(os.path.join(ROOT, 'src', 'note_proto.py')): exec(open(os.path.join(ROOT, 'src', 'note_proto.py'), encoding='utf-8').read())
P_ = lambda *x: ['note/' + i for i in x]
rows_ = [('Ghi chú cạnh tài liệu', P_('Beside', 'BesideDark', 'Write', 'Narrow')), ('Gõ và định dạng', P_('Syntax', 'Slash', 'Format', 'Formula', 'FormulaError')),
    ('Trích một đoạn PDF', P_('Quote1', 'Quote2', 'Quote3', 'QuoteNoNote')), ('Đi lại giữa ghi chú và nguồn', P_('Jump', 'Backlink')),
    ('Chữ từ AI và từ bản quét', P_('FromAI', 'FromOcr', 'PageOcr')), ('Ghi chú mới và khi có sự cố', P_('New', 'Reload', 'SaveFail', 'SourceLost', 'Conflict'))]
if os.path.exists(os.path.join(PROJECT, 'note', 'Prototype.dc.html')): rows_.insert(0, ('Bản chạy thử: bấm Play, kéo một câu trong trang PDF sang ghi chú', ['note/Prototype']))
layout('note', rows_)
