"""Tab Tìm kiếm (SEA, PDF-05). Chạy: python3 design/src/search.py"""
import sys, os; sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from zb import *
GT, BG, PN, BT, DT, TK = [p[0] for p in PDFS]
KV, PP, LSL, CH = NOTES
Q = 'kỳ vọng có điều kiện'
LEFT = 340 - 128  # trang chưa nhận dạng, khớp với sidebar mẫu

# ---------- hàm cục bộ ----------
# Chỗ khớp trong danh sách: chữ của danh sách theo theme, nền theo token --match. Theme tối giảm độ đậm để danh sách không chói.
CSS = '''
.z .sr-hit{display:grid;grid-template-columns:26px minmax(0,1fr);gap:6px;width:100%;padding:5px 8px 5px 8px;border-radius:var(--r-sm);position:relative}
.z .sr-hit:hover,.z .sr-hit.is-hover{background:var(--bg-hover)}
.z .sr-hit.is-selected{background:var(--bg-selected)}
.z .sr-hit .pg{font:500 11px/18px var(--font-ui);color:var(--text-secondary);text-align:right;font-variant-numeric:tabular-nums}
.z .sr-hit .tx{font:400 12px/18px var(--font-ui);color:var(--text-secondary);display:-webkit-box;-webkit-line-clamp:2;-webkit-box-orient:vertical;overflow:hidden;overflow-wrap:anywhere}
.z .sr-hit.is-selected .tx{color:var(--text-primary)}
.z .sr .m{color:var(--paper-text);background:var(--match);padding:1px 0;font-weight:500}
.z[data-theme="dark"] .sr .m{color:var(--text-primary);background:color-mix(in srgb,var(--match) 24%,transparent)}
.z .sr-hit .beside{position:absolute;right:4px;top:4px;background:var(--bg-raised);box-shadow:0 0 0 1px var(--border-subtle)}
.z .sr-file{display:flex;align-items:center;gap:6px;width:100%;height:28px;padding:0 8px 0 4px;border-radius:var(--r-sm);font-weight:500}
.z .sr-file:hover{background:var(--bg-hover)}
.z .sr-file .n{font:400 11px/16px var(--font-ui);color:var(--text-tertiary);font-variant-numeric:tabular-nums}
.z .sr-more{height:24px;padding:0 8px 0 40px;width:100%;border-radius:var(--r-sm);font:400 12px/16px var(--font-ui);color:var(--accent)}
.z .sr-more:hover{background:var(--bg-hover)}
.z .sr-note{display:flex;align-items:flex-start;gap:8px;padding:7px 12px;font:400 12px/16px var(--font-ui);color:var(--text-secondary);background:var(--bg-sunken)}
.z .sr-quote{display:inline-grid;place-items:center;flex:none;width:24px;height:24px;border-radius:var(--r-sm);font:600 15px/24px var(--font-read);color:var(--text-secondary)}
.z .sr-quote:hover{background:var(--bg-hover)} .z .sr-quote.is-on{background:var(--accent-soft);color:var(--accent)}
.z .sr-scope{display:inline-flex;align-items:center;gap:2px;height:24px;padding:0 4px 0 6px;border-radius:var(--r-sm);font:500 12px/16px var(--font-ui);white-space:nowrap}
.z .sr-scope:hover,.z .sr-scope.is-on{background:var(--bg-hover)}
.z .sr-beside{position:absolute;right:6px;top:4px;background:var(--bg-raised);box-shadow:0 0 0 1px var(--border-subtle)}
.z .sr-wrap{position:relative} .z .sr-wrap .sr-beside{opacity:0} .z .sr-wrap:hover .sr-beside,.z .sr-wrap .sr-beside:focus-visible{opacity:1}
.z .sr-i{font-style:italic}
.z .sr-ticks{position:absolute;top:0;bottom:0;right:4px;width:8px;z-index:2}
.z .sr-ticks i{position:absolute;left:0;right:0;height:3px;border-radius:1px;background:var(--match-current);box-shadow:0 0 0 .5px var(--match-current-line)}
.z .sr-ticks i.cur{left:-3px;height:5px;box-shadow:0 0 0 1px var(--match-current-line)}
.z .sr-find{position:absolute;top:8px;right:20px;z-index:6;width:400px;max-width:calc(100% - 28px);padding:6px;display:flex;align-items:center;gap:4px}
.z .sr-key{display:inline-flex;align-items:center;gap:4px;white-space:nowrap}
'''
def mk(s):
    """[[từ]] -> chỗ khớp; [[!từ]] -> chỗ khớp hiện tại."""
    return re.sub(r'\[\[(!?)(.*?)\]\]', lambda m: f'<span class="m{" cur" if m[1] else ""}">{m[2]}</span>', s.replace('E[X | Y]', 'E[X\u00a0|\u2060\u00a0Y]'))
def W(path, title, w, h, body, **k): return write(path, title, w, h, body, helmet=CSS, **k)

def hit(page, text, state='', tag_='', beside=False):
    t = f'<span style="display:inline-flex;vertical-align:middle;margin-right:5px">{tag_}</span>' if tag_ else ''
    b = f'<span class="beside z-ibtn sm" role="img" aria-label="Mở bên cạnh">{icon("columns-2",14)}</span>' if beside else ''
    return f'<button class="sr-hit {state}"><span class="pg">{page}</span><span class="tx">{t}{mk(text)}</span>{b}</button>'
def fgroup(name, n, hits, kind='pdf', more=0, opened=True, tag_=''):
    m = f'<button class="sr-more">Xem thêm {more} kết quả</button>' if more and opened else ''
    return (f'<div><button class="sr-file">{icon("chevron-down" if opened else "chevron-right",14,"ter")}{kind_icon(kind,14)}<span class="ell" style="flex:1">{name}</span>{tag_}<span class="n">{n}</span></button>'
            f'{"".join(hits) if opened else ""}{m}</div>')
def scope(label, on=False): return f'<button class="sr-scope {"is-on" if on else ""}" aria-label="Phạm vi tìm: {label}"><span class="ell">{label}</span>{icon("chevron-down",14,"ter")}</button>'
def panel(q=Q, count='', body='', sc='Project này', filt=0, exact=False, pin='', focus=True, sel=None, overlay='', scope_on=False, foot=None, width=256):
    """Sidebar ở chế độ tìm. Ô tìm giữ nguyên chỗ, danh sách file nhường chỗ cho kết quả."""
    f = field(q, 'Tìm trong project', state='is-focus' if focus else '', right=ibtn('x', 'Đóng tìm kiếm (Esc)', sm=True, size=14), label='Tìm trong project')
    f = f.replace('<label class="', '<label style="height:28px;padding-right:2px" class="', 1)
    q_ = f'<button class="sr-quote {"is-on" if exact else ""}" aria-pressed="{"true" if exact else "false"}" aria-label="Đúng cụm này" title="Đúng cụm này">“”</button>'
    ctl = (f'<div style="display:flex;align-items:center;justify-content:space-between;padding:0 8px 4px">{seg(["Tất cả", "PDF", "Ghi chú"], filt)}{q_}</div>'
           f'<div style="display:flex;align-items:center;gap:4px;padding:0 6px 6px 12px;min-height:30px" class="t-label sec num"><span class="ell" style="flex:1" role="status">{count}</span>{scope(sc, scope_on)}</div>')
    b = f'<div class="sr" style="position:relative;height:100%;display:flex;flex-direction:column">{ctl}{pin}<div style="flex:1;min-height:0;overflow:hidden;padding:4px 6px 0;display:flex;flex-direction:column;gap:6px;border-top:1px solid var(--border-subtle)">{body}</div>{overlay}</div>'
    if foot is None:
        foot = ('<span style="display:flex;gap:10px"><span class="sr-key">↑↓ Xem</span><span class="sr-key">Enter Mở</span><span class="sr-key">Ctrl Enter Bên cạnh</span></span>' if focus else '<span>Ctrl Shift F để tìm tiếp</span>')
    s = sidebar(search='§', body=b, foot=foot, width=width)
    s = s.replace(field('§', 'Tìm trong project', quiet=True, right=''), f)
    assert '§' not in s
    return s
def pending(n=LEFT, extra=''): return f'<div class="sr-note">{icon("scan-text",14,style="margin-top:1px")}<span style="flex:1">Còn {vn(n)} trang đang nhận dạng, kết quả có thể thiếu{extra}</span></div>'
def ticks(*pos, cur=None): return '<div class="sr-ticks" aria-hidden="true">' + ''.join(f'<i style="top:{p}%"{" class=cur" if p == cur else ""}></i>'.replace('class=cur', 'class="cur"') for p in pos) + '</div>'
def back(t='Quay lại Bài giảng tuần 5, tr. 12'): return f'<div style="position:absolute;right:24px;bottom:42px;z-index:4"><button class="z-btn z-float" style="border-radius:14px">{icon("arrow-left",14)}{t}<span class="ter" style="font-weight:400;font-size:11px">Alt ←</span></button></div>'
def gt142(paper='original', zoom=1, cur=2, all_=True):
    a = lambda i, t: f'<span class="m{" cur" if cur == i else ""}">{t}</span>'
    p = paper_expectation(paper, zoom=zoom, marks={'rv': f'{a(2, "kỳ vọng có điều kiện")} E[<i>X</i> | <i>Y</i>] là một biến ngẫu nhiên, nhận giá trị E[<i>X</i> | <i>Y</i> = <i>y</i>] khi <i>Y</i> = <i>y</i>'})
    return p.replace('4.3 Kỳ vọng có điều kiện', f'4.3 {a(1, "Kỳ vọng có điều kiện")}')
def bt23(paper='original', zoom=1): return paper_exercise(paper, zoom=zoom).replace('Tuần 5. Kỳ vọng có điều kiện', 'Tuần 5. <span class="m cur">Kỳ vọng có điều kiện</span>')
def bg12(zoom=1):
    return (f'<article class="z-paper" data-paper="original" style="zoom:{zoom}"><div class="run"><span>Bài giảng tuần 5</span><span>12</span></div><h2>Ôn lại: phân phối đồng thời</h2>'
            '<p>Hai biến ngẫu nhiên rời rạc <i>X</i> và <i>Y</i> có phân phối đồng thời p(<i>x</i>, <i>y</i>) = P(<i>X</i> = <i>x</i>, <i>Y</i> = <i>y</i>).</p>'
            '<p>Phân phối biên của <i>Y</i> thu được bằng cách cộng theo <i>x</i>. Phân phối của <i>X</i> khi biết <i>Y</i> = <i>y</i> là</p><div class="eq"><span>p(<i>x</i> | <i>y</i>) = p(<i>x</i>, <i>y</i>) / p<sub style="font-size:.65em"><i>Y</i></sub>(<i>y</i>)</span></div>'
            '<p>Phân phối có điều kiện vẫn là một phân phối xác suất: các giá trị không âm và có tổng bằng 1 với mỗi <i>y</i> cố định.</p><p><strong>Câu hỏi.</strong> Trung bình của phân phối này là gì, và nó phụ thuộc vào <i>y</i> như thế nào?</p></article>')

# ---------- danh sách kết quả mẫu: "kỳ vọng có điều kiện", 24 chỗ trong 5 tài liệu ----------
H_GT = [('142', '4.3 [[Kỳ vọng có điều kiện]]. Cho hai biến ngẫu nhiên rời rạc X và Y'), ('142', 'Vì vậy, [[kỳ vọng có điều kiện]] E[X | Y] là một biến ngẫu nhiên'), ('145', 'Tính chất tháp của [[kỳ vọng có điều kiện]] khi thêm thông tin')]
H_BG = [('14', '[[Kỳ vọng có điều kiện]] là trung bình của X trong nhóm Y = y'), ('21', 'Dự báo tốt nhất theo sai số bình phương là [[kỳ vọng có điều kiện]]')]
H_BT = [('23', 'Tuần 5. [[Kỳ vọng có điều kiện]]'), ('31', 'Dùng [[kỳ vọng có điều kiện]] theo lần gieo đầu tiên')]
H_KV = [('', '[[Kỳ vọng có điều kiện]]'), ('', '[[Kỳ vọng có điều kiện]] E[X | Y] là một biến ngẫu nhiên, nhận giá trị')]
def hs(rows, sel=None, hover=None): return [hit(p, t, 'is-selected' if i == sel else 'is-hover' if i == hover else '', beside=i == hover) for i, (p, t) in enumerate(rows)]
MO = ocr_low()
H_DT = [hit('57', 'Câu 2 (2 điểm). Tính [[kỳ vọng có điều kiện]] của X khi biết Y'), hit('91', 'Câu 3. Tinh [[ky vong co điều kiên]] cua X khi biêt Y', tag_=MO)]
def full(sel=('GT', 1), hover=None):
    s = lambda k: sel[1] if sel and sel[0] == k else None; h = lambda k: hover[1] if hover and hover[0] == k else None
    return (fgroup(GT, 9, hs(H_GT, s('GT'), h('GT')), more=6) + fgroup(BG, 6, hs(H_BG, s('BG'), h('BG')), more=4) + fgroup(BT, 4, hs(H_BT, s('BT'), h('BT')), more=2)
            + fgroup(DT, 3, [x.replace('"sr-hit ', '"sr-hit is-selected') if s('DT') == i else x for i, x in enumerate(H_DT)], more=1) + fgroup(KV, 2, hs(H_KV), 'note'))
CNT = '24 chỗ, 5 tài liệu'

# ---------- 1. Luồng chính ----------
def results(paper='original', theme='light', path='search/Results', title='Đang xem trước: ô tìm giữ focus, trang nhảy theo ↑↓'):
    W(path, title, 1440, 900, app(panel(count=CNT, body=full(), pin=pending()), [
        pane(tab(BG) + tab(GT, active=True, preview=True), well(gt142(paper, 1.1)) + ticks(3, 33.4, 33.9, 34.6, 48.3, 52, 71, 88.5, 93, cur=33.9), pdf_status(142, 420, 110), True, overlay=back())]), theme=theme)
results(); results('dark', 'dark', 'search/ResultsDark', 'Đang xem trước, tối')
W('search/Beside', 'Ctrl Enter: mở kết quả sang pane bên cạnh để so sánh', 1440, 900, app(panel(count=CNT, body=full(('BT', 0)), focus=False, pin=pending()), [
    pane(tab(BG) + tab(GT, active=True, preview=True), well(gt142(zoom=.9)) + ticks(3, 33.4, 33.9, 34.6, 48.3, 52, 71, 88.5, 93, cur=33.9), pdf_status(142, 420, 90)),
    pane(tab(BT, active=True), well(bt23(zoom=.9)) + ticks(14.7, 19.8, 20.4, 61, cur=14.7), pdf_status(23, 156, 90), True)]))

def recent(q, meta, state=''): return f'<button class="z-row {state}" style="padding-left:8px">{icon("history",14,"ter")}<span class="name ell">{q}</span><span class="meta">{meta}</span></button>'
RECENT = ('<div class="z-group" style="padding-left:8px">Tìm gần đây<span style="flex:1"></span>' + ibtn('trash-2', 'Xóa lịch sử tìm', sm=True, size=14) + '</div><div style="margin-top:-4px">'
          + recent('kỳ vọng có điều kiện', '24', 'is-hover') + recent('luật số lớn', '17') + recent('“hội tụ hầu chắc chắn”', '5') + recent('phân phối mũ', '31') + recent('moment generating', '8') + '</div>')
W('search/Before', 'Bắt đầu: Ctrl Shift F, các lần tìm gần đây', 1440, 900, app(panel('', 'Gõ không cần dấu', RECENT, foot='<span style="display:flex;gap:10px"><span>↑↓ Chọn</span><span>Enter Tìm lại</span><span>Esc Đóng</span></span>'), [
    pane(tab(BG, active=True) + tab(GT), well(bg12(1.1)), pdf_status(12, 38, 110), True)]))

# Nhảy vào trang quét
def scan(zoom=1.1):
    ln = 'style="margin:0 0 12px"'
    return scan_page('<div style="display:flex;justify-content:space-between;font-size:13px;line-height:19px;margin-bottom:28px"><span>Bộ môn Toán ứng dụng</span><span style="text-align:right">Đề số 1<br>Thời gian: 90 phút</span></div>'
            f'<p {ln}><strong>Câu 1</strong> (2 điểm). Một hộp có 5 bi đỏ và 3 bi xanh. Lấy lần lượt hai bi, không hoàn lại. Tính xác suất để bi thứ hai màu đỏ.</p>'
            f'<p {ln}><strong>Câu 2</strong> (2 điểm). Cho <i>X</i> có phân phối mũ với tham số 2. Tính P(<i>X</i> &gt; 1) và phương sai của <i>X</i>.</p>'
            f'<p {ln}><strong>Câu 3</strong> (3 điểm). Tính <span style="position:relative"><span class="m cur" style="mix-blend-mode:multiply">kỳ vọng có điều kiện</span></span> của <i>X</i> khi biết <i>Y</i>, với (<i>X</i>, <i>Y</i>) phân phối đều trên tam giác có đỉnh (0, 0), (1, 0), (1, 1).</p>'
            f'<p {ln}><strong>Câu 4</strong> (3 điểm). Gọi <i>S</i> là tổng của 100 biến ngẫu nhiên độc lập, cùng phân phối đều trên [0, 1]. Dùng định lý giới hạn trung tâm để tính gần đúng P(<i>S</i> &gt; 55).</p>'
            '<p style="text-align:center;margin-top:40px">Thí sinh không được sử dụng tài liệu.</p>', zoom, .55, page_tag(ocr_low(), zoom))
W('search/Scan', 'Kết quả trong trang quét, có nhãn OCR mờ', 1440, 900, app(panel(count=CNT, body=full(('DT', 1)), pin=pending()), [
    pane(tab(BG) + tab(DT, active=True, preview=True), well(scan(), readmap=False) + ticks(16.8, 26.8, 31, cur=26.8), pdf_status(91, 340, 110), True, overlay=back())]))

# ---------- 2. Gõ, lọc, phạm vi: riêng cột sidebar ----------
PH = 780
def P_(path, title, side, w=256): W('search/' + path, title, w, PH, f'<div style="height:100%;display:flex">{side}</div>')
P_('Fold', 'Gõ không dấu', panel('ky vong', '86 chỗ, 6 tài liệu', pin=pending(), body=
    fgroup(GT, 38, [hit('121', 'Chương 4. [[Kỳ vọng]]'), hit('122', 'Định nghĩa 4.1. [[Kỳ vọng]] của biến ngẫu nhiên rời rạc X là'), hit('142', '4.3 [[Kỳ vọng]] có điều kiện')], more=35)
    + fgroup(BG, 19, [hit('3', 'Nhắc lại [[kỳ vọng]] và phương sai'), hit('14', '[[Kỳ vọng]] có điều kiện là trung bình của X trong nhóm')], more=17)
    + fgroup(TK, 12, [hit('64', 'Ước lượng không chệch có [[kỳ vọng]] bằng tham số')], more=11)
    + fgroup(BT, 10, [hit('12', 'Bài 3.2. Tính [[kỳ vọng]] của số lần gieo')], more=9)
    + fgroup(DT, 5, [hit('91', 'Tinh [[ky vong]] co điều kiên cua X', tag_=MO)], more=4)))
P_('Exact', 'Đúng cụm: nút “” hoặc tự gõ ngoặc kép', panel('“luật số lớn”', '17 chỗ, 4 tài liệu', exact=True, body=
    fgroup(GT, 8, [hit('188', '6.1 [[Luật số lớn]]'), hit('190', 'Định lý 6.2 ([[Luật số lớn]] yếu). Cho X₁, X₂, … độc lập, cùng phân phối'), hit('195', '[[Luật số lớn]] mạnh cho hội tụ hầu chắc chắn')], more=5)
    + fgroup(TK, 5, [hit('41', 'Trung bình mẫu tiến về kỳ vọng theo [[luật số lớn]]'), hit('43', 'Vì sao cần [[luật số lớn]] khi ước lượng')], more=3)
    + fgroup(DT, 2, [hit('12', 'Câu 4. Phát biểu [[luật số lớn]] yếu'), hit('66', 'Dùng [[luật số lớn]] để giải thích')])
    + fgroup(LSL, 2, [hit('', '[[Luật số lớn]]'), hit('', '[[Luật số lớn]] nói về trung bình của nhiều lần thử')], 'note')))
P_('Loose', 'Không có đúng cụm: hiện trang có đủ các từ', panel('phương sai điều kiện', '6 trang, 3 tài liệu', pin=f'<div class="sr-note"><span>Không có đúng cụm này. Đây là các trang có đủ các từ.</span></div>', body=
    fgroup(GT, 3, [hit('143', '[[Phương sai]] của X khi có [[điều kiện]] Y = y được tính theo'), hit('144', 'Phân tích [[phương sai]] toàn phần theo kỳ vọng có [[điều kiện]]'), hit('161', 'với [[điều kiện]] [[phương sai]] hữu hạn')])
    + fgroup(BG, 2, [hit('27', '[[Phương sai]] trong nhóm, có [[điều kiện]] theo Y'), hit('28', 'Tổng [[phương sai]] gồm hai phần, xét theo [[điều kiện]]')])
    + fgroup(BT, 1, [hit('35', 'Kiểm tra [[điều kiện]] rồi tính [[phương sai]]')])))
def mi(label, meta='', on=False, ic=None): return f'<button class="item {"is-on" if on else ""}" role="menuitemradio" aria-checked="{"true" if on else "false"}">{icon("check",14) if on else "<span style=&quot;width:14px&quot;></span>".replace("&quot;", chr(34))}<span class="ell">{label}</span><span class="meta">{meta}</span></button>'
menu = f'<div class="z-float z-menu" role="menu" style="position:absolute;z-index:6;top:62px;right:6px;width:236px">{mi("File này", "Bài giảng tuần 5")}{mi("Project này", "6 PDF, 4 ghi chú", True)}{mi("Mọi project", "31 PDF, 22 ghi chú")}</div>'
P_('Scope', 'Đổi phạm vi', panel(count=CNT, body=full(None), overlay=menu, scope_on=True, pin=''))
def pj(name, n): return f'<div style="display:flex;align-items:center;gap:6px;padding:4px 8px 0 6px" class="t-label-on sec">{icon("library",14,style="color:var(--accent)")}<span class="ell" style="flex:1">{name}</span><span class="t-small ter num">{n}</span></div>'
P_('All', 'Mọi project: nhóm theo project trước', panel(count='39 chỗ, 8 tài liệu', sc='Mọi project', body=
    f'<div>{pj("Xác suất", 24)}{fgroup(GT, 9, hs(H_GT[:2]), more=7)}{fgroup(BG, 6, hs(H_BG[:1]), more=5)}{fgroup(BT, 4, [], opened=False)}{fgroup(DT, 3, [], opened=False)}{fgroup(KV, 2, [], "note", opened=False)}</div>'
    f'<div>{pj("Học máy", 15)}{fgroup("Pattern Recognition", 8, [hit("47", "Hàm hồi quy là [[kỳ vọng có điều kiện]] của t khi biết x")], more=7)}{fgroup("Bài giảng hồi quy", 5, [hit("9", "Mục tiêu: ước lượng [[kỳ vọng có điều kiện]] E[Y | X]")], more=4)}{fgroup("Hồi quy tuyến tính", 2, [], "note", opened=False)}</div>'))
P_('Notes', 'Chỉ ghi chú: hiện tiêu đề mục thay số trang', panel('kỳ vọng', '7 chỗ, 3 ghi chú', filt=2, body=
    ''.join(fgroup(n, c, [f'<button class="sr-hit" style="grid-template-columns:minmax(0,1fr);padding-left:40px;gap:0"><span class="tx">{mk(t)}</span><span class="t-small ter ell">{s}</span></button>' for t, s in r], 'note') for n, c, r in [
        (KV, 3, [('[[Kỳ vọng]] có điều kiện', 'Tiêu đề'), ('[[Kỳ vọng]] có điều kiện E[X | Y] là một biến ngẫu nhiên', 'Trích từ Giáo trình, tr. 142'), ('Đọc lại [[kỳ vọng]] toàn phần', 'Còn phải làm')]),
        (PP, 3, [('Nhị thức: [[kỳ vọng]] np', 'Phân phối nhị thức'), ('Mũ: [[kỳ vọng]] 1/λ', 'Phân phối mũ'), ('Poisson: [[kỳ vọng]] và phương sai cùng bằng λ', 'Phân phối Poisson')]),
        (CH, 1, [('Vì sao phân phối Cauchy không có [[kỳ vọng]]?', 'Tuần 4')])])))

# ---------- 3. Trạng thái ----------
def empty(ic, head, text, acts=''): return f'<div style="display:flex;flex-direction:column;align-items:flex-start;gap:8px;padding:20px 8px">{icon(ic,20,"ter")}<strong style="font-weight:600">{head}</strong><span class="sec t-label" style="line-height:18px">{text}</span><div style="display:flex;flex-direction:column;align-items:flex-start;gap:6px;margin-top:6px">{acts}</div></div>'
P_('None', 'Không có kết quả', panel('hàm đặc trưng', '0 kết quả', pin=pending(), foot='<span>Esc Đóng</span>', body=empty('file-search', 'Không thấy “hàm đặc trưng” trong 6 PDF và 4 ghi chú', 'Có thể tài liệu dùng cách gọi khác, hoặc từ này nằm ở trang chưa nhận dạng xong.', btn('Tìm trong mọi project', ic='library'))))
P_('NoneFilter', 'Không có vì đang lọc', panel('phân phối mũ', '0 kết quả', filt=2, foot='<span>Esc Đóng</span>', body=empty('notebook-pen', 'Không có ghi chú nào chứa “phân phối mũ”', 'Có 31 chỗ khớp trong PDF.', btn('Xem 31 chỗ trong PDF', ic='file-text'))))
NEW = tag('Mới')
P_('Pending', 'Đang nhận dạng chữ: kết quả mới thêm vào cuối', panel(count='26 chỗ, 5 tài liệu', pin=pending(148), body=
    fgroup(GT, 9, hs(H_GT, 1), more=6) + fgroup(BG, 6, hs(H_BG), more=4) + fgroup(BT, 4, [], opened=False) + fgroup(KV, 2, [], 'note', opened=False)
    + fgroup(DT, 5, [H_DT[0], hit('178', 'Tính [[kỳ vọng có điều kiện]] của tổng', tag_=NEW), hit('184', 'Câu 1. Nêu định nghĩa [[kỳ vọng có điều kiện]]', tag_=NEW)], more=2)))
P_('Failed', 'Có trang không nhận dạng được', panel(count=CNT, body=full(None), pin=f'<div class="sr-note">{icon("triangle-alert",14,style="margin-top:1px;color:var(--warning)")}<span style="flex:1">3 trang chưa nhận dạng được nên không tìm được. <a href="#">Xem 3 trang</a></span></div>'))
spin = icon("loader-circle",14,"z-spin",style="margin-top:1px")
P_('Rebuild', 'Đang dựng lại chỉ mục', panel(count='11 chỗ, 2 tài liệu', pin=f'<div class="sr-note" style="flex-direction:column;gap:6px;align-items:stretch"><span style="display:flex;gap:8px">{spin}<span>Đang dựng lại chỉ mục tìm kiếm, 2 trong 6 PDF đã xong. Bạn vẫn đọc và ghi chú bình thường.</span></span>{progress(33)}</div>', body=fgroup(GT, 9, hs(H_GT), more=6) + fgroup(KV, 2, hs(H_KV), 'note')))
P_('Related', 'P1: nhóm “Liên quan” theo ý nghĩa, tách riêng', panel('trung bình theo nhóm', '2 chỗ, 1 tài liệu', body=
    fgroup(BG, 2, [hit('14', 'E[X | Y = y] là [[trung bình theo nhóm]] Y = y'), hit('16', 'So [[trung bình theo nhóm]] với trung bình chung')])
    + f'<div style="border-top:1px solid var(--border-subtle);margin:6px 2px 0;padding-top:8px"><div style="padding:0 6px 4px" class="t-label"><span style="font-weight:600" class="sec">Liên quan</span><br><span class="ter t-small">Gần nghĩa, không chứa đúng từ đã gõ</span></div>'
    + fgroup(GT, 2, [hit('142', 'Vì vậy, kỳ vọng có điều kiện E[X | Y] là một biến ngẫu nhiên'), hit('143', 'Kỳ vọng toàn phần: E[E[X | Y]] = E[X]')]) + fgroup(PN, 1, [hit('88', 'Conditional expectation as averaging over the partition')]) + '</div>'))

# ---------- 4. Tìm trong file (Ctrl+F) ----------
def findbar(q, n, err=False, acts='', dis=False):
    f = field(q, 'Tìm trong file', state='is-focus', right=f'<span class="t-small num" style="white-space:nowrap;color:var(--{"danger" if err else "text-tertiary"})">{n}</span>', label='Tìm trong file').replace('<label class="', '<label style="height:28px;flex:1;width:auto;min-width:0" class="', 1)
    return (f'<div class="z-float sr-find" role="search" aria-label="Tìm trong file">{f}{ibtn("arrow-up","Chỗ trước (Shift Enter)",sm=True,size=14,disabled=dis)}{ibtn("arrow-down","Chỗ sau (Enter)",sm=True,size=14,disabled=dis)}'
            f'{ibtn("library","Tìm trong cả project (Ctrl Shift F)",sm=True,size=14)}{ibtn("x","Đóng (Esc)",sm=True,size=14)}</div>{acts}')
W('search/Find', 'Ctrl F: tìm trong file đang mở, chỉ trong pane đang focus', 1200, 750, app(sidebar(GT, (GT, KV)), [
    pane(tab(GT, active=True), well(gt142(zoom=.8)) + ticks(3, 33.4, 33.9, 34.6, 48.3, 52, 71, 88.5, 93, cur=33.9) + findbar('ky vong co dieu kien', '3 / 9'), pdf_status(142, 420, 80), True, 55),
    pane(tab(KV, 'note', True), note_expectation(caret=False), note_status(), flex=45)]))
nf = (f'<div class="z-float" style="position:absolute;top:54px;right:20px;z-index:5;width:400px;max-width:calc(100% - 28px);padding:10px 12px;display:flex;align-items:center;gap:8px"><span class="t-label" style="flex:1">Không có trong file này.</span>{btn("Xem 17 chỗ trong project", ic="library")}</div>')
W('search/FindNone', 'Ctrl F không thấy: chuyển sang tìm cả project', 1200, 750, app(sidebar(BG, (BG,)), [
    pane(tab(BG, active=True) + tab(GT), well(bg12(.95)) + findbar('luật số lớn', '0 / 0', True, nf, True), pdf_status(12, 38, 95), True)]))

exec(open(os.path.join(ROOT, 'src', 'search_proto.py'), encoding='utf-8').read())
layout('search', [('Bản chạy thử: bấm Play rồi gõ “ky vong”, ↑↓ để xem trước, Enter để mở, Ctrl Enter để mở bên cạnh', ['search/Prototype']),
    ('Tìm trong cả project', ['search/Before', 'search/Results', 'search/ResultsDark', 'search/Beside', 'search/Scan']),
    ('Cách gõ, lọc và phạm vi', ['search/' + x for x in ('Fold', 'Exact', 'Loose', 'Notes', 'Scope', 'All')]),
    ('Trạng thái', ['search/' + x for x in ('Pending', 'None', 'NoneFilter', 'Failed', 'Rebuild', 'Related')]),
    ('Tìm trong một file', ['search/Find', 'search/FindNone'])])
