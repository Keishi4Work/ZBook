import re
import sys, os; sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from zb import *
GT, KV, BT, DT, TK, BG = 'Giáo trình Xác suất', 'Kỳ vọng có điều kiện', 'Bài tập có lời giải', 'Đề thi các năm (scan)', 'Thống kê nhập môn', 'Bài giảng tuần 5'
Q = chr(34)
UI = 'font:400 13px/20px var(--font-ui);color:var(--text-primary);text-align:left;font-style:normal'

# ---------- hàm cục bộ của tab Đọc PDF ----------
def at(html_, zoom=1, left='64px', dy=0, z=6, right=None):
    """Lớp nổi neo vào đúng dòng chữ: đặt ngay trước đoạn chọn trong trang. Không bị phóng theo zoom của trang."""
    side = f'right:{right}' if right else f'left:{left}'
    return f'<span style="position:absolute;{side};z-index:{z};{UI}"><span style="position:absolute;{"right:0" if right else "left:0"};zoom:{1/zoom:.4f};top:{dy}px;white-space:nowrap">{html_}</span></span>'
pagetag = page_tag
def into(paper, extra):  # chèn lớp phủ vào cuối một trang
    return paper.replace('</article>', extra + '</article>')
def hl(t, c=''): return f'<span class="hl {c}">{t}</span>'
def sel(t): return f'<span class="sel">{t}</span>'
RV = 'kỳ vọng có điều kiện E[<i>X</i> | <i>Y</i>] là một biến ngẫu nhiên, nhận giá trị E[<i>X</i> | <i>Y</i> = <i>y</i>] khi <i>Y</i> = <i>y</i>'
THM = '<strong>Định lý 4.5</strong> (Kỳ vọng toàn phần). <em>Nếu E|X| &lt; ∞ thì E[E[X | Y]] = E[X].</em>'
def paper_next(paper='original', zoom=1, width=612, mark=''):
    return (f'<article class="z-paper" data-paper="{paper}" style="width:{width}px;zoom:{zoom}"><div class="run"><span>Chương 4. Kỳ vọng</span><span>143</span></div>'
            '<h2>4.4 Phương sai có điều kiện</h2>'
            f'<p>{mark}Phương sai của <i>X</i> khi biết <i>Y</i> đo mức phân tán còn lại của <i>X</i> sau khi đã biết giá trị của <i>Y</i>.</p>'
            '<div class="eq"><span>Var(<i>X</i> | <i>Y</i>) = E[<i>X</i><sup style="font-size:.65em">2</sup> | <i>Y</i>] − (E[<i>X</i> | <i>Y</i>])<sup style="font-size:.65em">2</sup></span></div>'
            '<p><strong>Định lý 4.8</strong> (Phương sai toàn phần). <em>Nếu E[X²] &lt; ∞ thì</em></p>'
            '<div class="eq"><span>Var(<i>X</i>) = E[Var(<i>X</i> | <i>Y</i>)] + Var(E[<i>X</i> | <i>Y</i>]).</span></div>'
            f'<p><strong>Ví dụ 4.9.</strong> Với con xúc xắc ở Ví dụ 4.6, phương sai trong mỗi nhóm chẵn, lẻ đều bằng {frac(8,3)}, còn phương sai giữa hai trung bình nhóm là {frac(1,4)}. Do đó Var(<i>X</i>) = {frac(8,3)} + {frac(1,4)} = {frac(35,12)}.</p>'
            '<p>Số hạng thứ nhất là phần dao động bên trong từng nhóm. Số hạng thứ hai là phần dao động giữa các nhóm.</p></article>')
def paper_scan(n=129, zoom=1, blur=.25, sel_=False, extra='', sharp=False):
    """Trang quét: hơi nghiêng, mép xám, mực không đều. Chỉ dùng filter và token."""
    q2 = 'Tính xác suất để người đó thực sự mắc bệnh.'
    body = ('<div style="display:flex;justify-content:space-between;margin-bottom:22px;font-size:13px;line-height:19px"><span>Bộ môn Toán ứng dụng</span><span style="text-align:right">Đề số 2<br>Thời gian: 90 phút</span></div>'
            '<h2 style="text-align:center;margin-bottom:20px">Đề thi cuối kỳ. Môn Xác suất</h2>'
            '<p><strong>Câu 1</strong> (2 điểm). Một hộp có 5 bi đỏ và 7 bi xanh. Lấy ngẫu nhiên 3 bi. Tính xác suất để có đúng 2 bi đỏ.</p>'
            f'<p><strong>Câu 2</strong> (3 điểm). Một xét nghiệm cho kết quả đúng ở 95% người mắc bệnh và 90% người không mắc. Tỉ lệ mắc bệnh là 2%. Một người có kết quả dương tính. {sel(q2) if sel_ else q2}</p>'
            '<p><strong>Câu 3</strong> (3 điểm). Cho <i>X</i> có phân phối mũ với tham số λ. Chứng minh rằng P(<i>X</i> &gt; <i>s</i> + <i>t</i> | <i>X</i> &gt; <i>s</i>) = P(<i>X</i> &gt; <i>t</i>).</p>'
            '<p><strong>Câu 4</strong> (2 điểm). Gọi <i>N</i> là số lần tung một đồng xu cân đối cho tới khi có hai mặt ngửa liên tiếp. Tính E[<i>N</i>].</p>')
    return scan_page(body, zoom, blur, extra)
def paper_old(zoom=1, extra=''):  # giáo trình cũ, lớp chữ TCVN3 hỏng
    return (f'<article class="z-paper" data-paper="soft" style="zoom:{zoom}"><div class="run"><span>Thống kê nhập môn</span><span>37</span></div><h2>§3. Ước lượng điểm</h2>'
            '<p>Giả sử <i>X</i> là biến ngẫu nhiên có kỳ vọng μ chưa biết. Từ mẫu <i>X</i><sub style="font-size:.65em">1</sub>, …, <i>X</i><sub style="font-size:.65em"><i>n</i></sub> ta lập trung bình mẫu và dùng nó làm ước lượng cho μ.</p>'
            '<p><strong>Định nghĩa 3.1.</strong> <em>Thống kê T được gọi là ước lượng không chệch của tham số θ nếu E[T] = θ với mọi giá trị có thể có của θ.</em></p>'
            f'<div class="eq"><span>E[<i>X̄</i>] = {frac(1,"<i>n</i>")} ∑<sub style="font-size:.65em"><i>i</i></sub> E[<i>X</i><sub style="font-size:.65em"><i>i</i></sub>] = μ</span></div>'
            '<p>Vậy trung bình mẫu là ước lượng không chệch của kỳ vọng. Tính chất này đúng với mọi phân phối có kỳ vọng hữu hạn.</p>'
            '<p><strong>Định nghĩa 3.2.</strong> <em>Ước lượng không chệch có phương sai nhỏ nhất được gọi là ước lượng hiệu quả.</em></p>'
            f'<p><strong>Ví dụ.</strong> Phương sai của trung bình mẫu bằng σ² chia cho <i>n</i>, nên mẫu càng lớn thì ước lượng càng ít dao động.</p>{extra}</article>')
def col(top, body): return f'<div style="position:absolute;inset:0;display:flex">{top}<div style="flex:1;min-width:0;position:relative">{body}</div></div>'
def stbtn(text, on=True, ic='', tone='', label=''):
    c = f'color:var(--{tone});' if tone else ''
    return f'<button class="z-btn ghost {"is-hover" if on else ""}" style="height:20px;padding:0 6px;border-radius:4px;font:inherit;gap:5px;{c}"{f" aria-label={Q}{label}{Q}" if label else ""}>{ic}{text}</button>'
def status(page=142, total=420, zoom=125, left='', page_on=False, zoom_on=False, outline_on=False, page_html=None):
    s = pdf_status(page, total, zoom, left)
    s = s.replace(f'<span>{page} / {total}</span>', page_html or stbtn(f'{page} / {total}', page_on, label='Tới trang'))
    s = s.replace(f'<span>{zoom}%</span>', stbtn(f'{zoom}%', zoom_on, label='Cách hiển thị trang'))
    return s.replace('class="z-ibtn sm " aria-label="Mục lục"', 'class="z-ibtn sm is-on" aria-label="Mục lục"') if outline_on else s
OUT = [(1,'1. Không gian xác suất',1),(1,'2. Biến ngẫu nhiên',48),(1,'3. Phân phối đồng thời',92),(1,'4. Kỳ vọng',121),(2,'4.1 Định nghĩa',121),(2,'4.2 Tính chất',130),(2,'4.3 Kỳ vọng có điều kiện',142),(2,'4.4 Phương sai có điều kiện',143),
       (1,'5. Bất đẳng thức',160),(1,'6. Luật số lớn',188),(1,'7. Định lý giới hạn trung tâm',226),(1,'8. Xích Markov',271),(1,'9. Quá trình Poisson',318),(1,'Phụ lục',370),(1,'Lời giải chọn lọc',392)]
def outline(cur='4.3 Kỳ vọng có điều kiện', width=264, body=None):
    def r(l, t, p):
        ar = icon('chevron-down' if t.startswith('4. ') else 'chevron-right', 14, style='color:var(--text-tertiary)') if l == 1 and t[0].isdigit() else '<span style="width:14px;flex:none"></span>'
        return f'<button class="z-row {"is-selected" if t==cur else ""}" style="gap:4px;padding-left:{6 if l==1 else 20}px">{ar}<span class="name ell">{t}</span><span class="meta">{p}</span></button>'
    return (f'<aside aria-label="Mục lục" style="width:{width}px;flex:none;height:100%;background:var(--bg-surface);border-right:1px solid var(--border-subtle);display:flex;flex-direction:column"><div style="display:flex;align-items:center;height:36px;padding:0 6px 0 14px;flex:none"><span class="t-label-on" style="flex:1">Mục lục</span>{ibtn("x","Đóng mục lục",sm=True,size=14)}</div>'
            + (body or f'<div style="padding:0 6px;display:flex;flex-direction:column;gap:1px">{"".join(r(*o) for o in OUT)}</div>') + '</aside>')
def back(p=142, right=20): return f'<div style="position:absolute;right:{right}px;bottom:42px;z-index:4"><button class="z-btn z-float" style="border-radius:14px">{icon("arrow-left",14)}Quay lại tr. {p}<span class="ter" style="font-weight:400;font-size:11px">Alt ←</span></button></div>'
def pop(body, width=320, style=''): return f'<div class="z-float" style="width:{width}px;padding:14px;display:flex;flex-direction:column;gap:10px;{style}">{body}</div>'
def ocrpop(title, right, pct, text, acts, width=320, style='', extra=''):
    return pop(f'<div style="display:flex;justify-content:space-between;gap:8px"><span style="font-weight:600">{title}</span><span class="sec num">{right}</span></div>{progress(pct) if pct is not None else ""}<span class="sec" style="text-wrap:pretty">{text}</span>{extra}<div style="display:flex;gap:8px">{acts}</div>', width, style)
def items(rows_):
    out = ''
    for r in rows_:
        if r is None: out += '<hr>'; continue
        ic, t, meta, on = (*r, '', '')[:4] if len(r) < 4 else r
        out += f'<button class="item {"is-on" if on else ""}">{icon(ic) if ic else "<span style=" + Q + "width:16px" + Q + "></span>"}<span class="ell">{t}</span><span class="meta">{meta}</span></button>'
    return out
def recent(cur=1):
    L = [(GT,'pdf','tr. 142'),(BT,'pdf','tr. 23'),(KV,'note',''),(BG,'pdf','tr. 38')]
    return ''.join(f'<div class="z-row {"is-selected" if i==cur else ""}" style="height:32px">{kind_icon(k)}<span class="name ell">{n}</span><span class="meta">{m}</span></div>' for i,(n,k,m) in enumerate(L))
def center(body, w=380): return f'<div style="position:absolute;inset:0;display:grid;place-items:center;background:var(--bg-sunken)"><div style="width:{w}px;max-width:calc(100% - 48px);display:flex;flex-direction:column;align-items:center;gap:12px;text-align:center">{body}</div></div>'
def acts(*b): return f'<div style="display:flex;gap:8px;justify-content:center;margin-top:4px">{"".join(b)}</div>'
def panebox(tabs, content, status_): return f'<div class="z-win">{pane(tabs, content, status_, True)}</div>'
blankst = '<div class="z-status"></div>'

# ---------- 1. Màn đọc ----------
W, H = 1440, 900
def read(paper='original', theme='light', z=1.25, marks=None, overlay='', tabs=None, st=None, extra=None, foot='', shift=0, over='', sidekw={}):
    m = {'rv': hl(RV), **(marks or {})}
    t = tabs or tab(GT, active=True) + tab(BG) + tab(BT, preview=True)
    c = well(paper_expectation(paper, zoom=z, marks=m), paper_next(paper, zoom=z), shift=shift)
    return app(sidebar(GT, (GT,), **sidekw), [pane(t, extra(c) if extra else c, st or status(), True, overlay=overlay)], over)
write('pdf/Reading', 'Đang đọc, sáng', W, H, read())
write('pdf/ReadingDark', 'Đang đọc, tối, trang Tối', W, H, read('dark'), theme='dark')
write('pdf/Outline', 'Mục lục mở bằng nút ở góc trái thanh dưới', W, H, read(z=1.12, extra=lambda c: col(outline(), c), st=status(zoom=112, outline_on=True)))
write('pdf/Jump', 'Vừa nhảy từ mục lục: chip đưa về chỗ cũ', W, H, app(sidebar(GT, (GT,)), [pane(tab(GT, active=True) + tab(BG) + tab(BT, preview=True),
    col(outline('4.4 Phương sai có điều kiện'), well(paper_next(zoom=1.12))), status(143, zoom=112, outline_on=True), True, overlay=back())]))
viewmenu = (f'<div class="z-float z-menu" style="position:absolute;right:8px;bottom:32px;width:264px;z-index:6">'
    + items([('check','Vừa bề rộng','Ctrl 0',1),('','Vừa cả trang','',''),('','Kích thước thật','100%','')])
    + f'<hr><div style="display:flex;align-items:center;justify-content:space-between;padding:4px 4px 4px 8px"><span>Màu trang</span>{seg(["Gốc","Dịu","Tối"],1)}</div></div>')
write('pdf/View', 'Nhấn vào mức zoom: cách xem và màu trang của riêng file này', W, H, read('soft', overlay=viewmenu, st=status(zoom_on=True)))
gotost = f'<label class="z-field is-focus" style="height:20px;width:44px;padding:0 6px;border-radius:4px;font-size:11px"><input aria-label="Tới trang" value="188" style="text-align:center"></label><span style="padding:0 4px">/ 420</span>'
goto = f'<div class="z-float" style="position:absolute;left:50%;transform:translateX(-50%);bottom:32px;z-index:6;padding:6px 10px;display:flex;gap:10px;align-items:center;white-space:nowrap"><span>6. Luật số lớn</span><span class="ter t-label">Enter để tới</span></div>'
write('pdf/GoTo', 'Nhấn vào số trang để gõ trang cần tới, thấy trước tên mục', W, H, read(overlay=goto, st=status(page_html=gotost)))

# ---------- 2. Chuyển giữa các PDF ----------
sw = f'<div class="z-float" role="listbox" aria-label="Tab dùng gần đây" style="position:absolute;z-index:7;top:140px;left:50%;transform:translateX(-50%);width:380px;padding:6px;display:flex;flex-direction:column;gap:1px">{recent()}<div class="t-small ter" style="padding:6px 10px 4px;display:flex;justify-content:space-between"><span>Giữ Ctrl, nhấn Tab để đi tiếp</span><span>Thả Ctrl để mở</span></div></div>'
write('pdf/Switcher', 'Ctrl Tab: danh sách theo thứ tự dùng gần nhất, kèm trang đang đọc dở', W, H, read(overlay=sw, tabs=tab(GT, active=True) + tab(BG) + tab(BT) + tab(KV,'note')))
def mt(n, k='pdf', **a):
    t = tab(n, k, **a)
    if not a.get('active'): t = re.sub(r'<span class="x">.*?</span></div>', '</div>', t)  # tab co hẹp chỉ hiện nút đóng khi hover
    return t.replace('class="z-tab', 'style="flex:0 1 auto;min-width:104px" class="z-tab', 1)
many = mt(GT, active=True) + mt(BG) + mt(BT) + mt('Probability notes') + mt(DT)
more = f'<span style="flex:1"></span><span style="display:grid;place-items:center;width:34px;flex:none">{ibtn("chevron-down","Tất cả tab","is-hover",sm=True,size=14)}</span>'
def allrow(n, k, m, st=''): return f'<button class="item {st}">{kind_icon(k)}<span class="ell">{n}</span><span class="meta">{m}</span></button>'
allm = (f'<div class="z-float z-menu" style="position:absolute;top:32px;right:6px;width:280px;z-index:7">{allrow(GT,"pdf","tr. 142","is-on")}{allrow(BG,"pdf","tr. 38")}{allrow(BT,"pdf","tr. 23")}{allrow("Probability notes","pdf","tr. 47")}{allrow(DT,"pdf","tr. 129")}{allrow(TK,"pdf","tr. 1")}{allrow(KV,"note","")}<hr>{items([("x","Đóng các tab khác","","")])}</div>')
write('pdf/TabsMany', 'Nhiều tab trong pane hẹp: tab co lại, phần còn lại nằm trong danh sách', W, H, app(sidebar(GT, (GT, 'Luật số lớn')), [
    pane(many + more, well(paper_expectation(zoom=.9)), status(zoom=90), True, overlay=allm),
    pane(tab('Luật số lớn', 'note', True), '<div class="z-note"><h1>Luật số lớn</h1><p>Trung bình của nhiều lần quan sát độc lập tiến dần về kỳ vọng.</p><p>Cần kỳ vọng hữu hạn. Phân phối Cauchy là phản ví dụ.</p></div>', note_status(21))]))
tabm = f'<div class="z-float z-menu" style="position:absolute;left:470px;top:62px;width:260px;z-index:8">{items([("columns-2","Mở bên cạnh","Alt bấm",1),("notebook-pen","Mở ghi chú kèm","",""),None,("book-open-check","Đánh dấu đã đọc tới đây","",""),None,("x","Đóng","Ctrl W",""),("","Đóng các tab khác","","")])}</div>'
write('pdf/TabMenu', 'Chuột phải vào tab', W, H, read(over=tabm + pointer(462, 52)))

# ---------- 3. Hai pane ----------
def dragtab():
    t = tab(GT, active=True) + tab(BT).replace('class="z-tab', 'style="opacity:.5" class="z-tab')
    ov = f'<div style="position:absolute;left:256px;right:0;top:70px;bottom:26px">{drop("Mở bên phải","50%","50%","columns-2")}</div>' + ghost(BT, 'pdf', 1130, 330) + pointer(1120, 322)
    return read(tabs=t, over=ov)
write('pdf/DragTab', 'Kéo tab vào mép phải: thấy trước nửa màn hình sẽ mở', W, H, dragtab())
write('pdf/SplitPdf', 'Thả xong: bài tập mở cạnh lý thuyết', W, H, app(sidebar(BT, (GT,)), [
    pane(tab(GT, active=True), well(paper_expectation(zoom=.9, marks={'rv': hl(RV)}), paper_next(zoom=.9)), status(zoom=90)),
    pane(tab(BT, active=True), well(paper_exercise(zoom=.9)), status(23, 156, 90), True)]))
write('pdf/SplitPdfDark', 'Hai PDF cạnh nhau, tối, mỗi file một màu trang', W, H, app(sidebar(BT, (GT,)), [
    pane(tab(GT, active=True), well(paper_expectation('dark', zoom=.9, marks={'rv': hl(RV)}), paper_next('dark', zoom=.9)), status(zoom=90)),
    pane(tab(BT, active=True), well(paper_exercise('soft', zoom=.9)), status(23, 156, 90), True)]), theme='dark')
write('pdf/SamePdf', 'Cùng một file ở hai pane, mỗi bên một vị trí', W, H, app(sidebar(GT, (GT,)), [
    pane(tab(GT, active=True), well(paper_expectation(zoom=.9, marks={'rv': hl(RV)})), status(zoom=90)),
    pane(tab(GT, active=True), well(paper_next(zoom=.9)), status(143, zoom=90), True)]))
osg = (f'<div class="z-ghost" style="left:760px;top:372px">{kind_icon("pdf")}3 file PDF</div>' + pointer(750, 364))
write('pdf/DropOS', 'Kéo PDF từ ngoài vào: thêm vào project và mở luôn', W, H, read(over=f'<div style="position:absolute;left:256px;right:0;top:70px;bottom:26px">{drop("Thêm vào Xác suất và mở tại đây", ic="file-plus")}</div>' + osg))
def drag_divider():
    a = app(sidebar(GT, (GT,)), [pane(tab(GT, active=True), well(paper_expectation(zoom=1.09, marks={'rv': hl(RV)}), paper_next(zoom=1.09)), status(zoom=109), True, flex=60),
        pane(tab(BT, active=True), well(paper_exercise(zoom=.72)), status(23, 156, 72), flex=40)], f'<svg style="position:absolute;left:955px;top:430px;z-index:9" width="24" height="24" viewBox="0 0 24 24" aria-hidden="true"><path d="M1 12l6-6v4h10V6l6 6-6 6v-4H7v4z" fill="var(--text-primary)" stroke="var(--bg-surface)" stroke-width="1.5"></path></svg>')
    return a.replace('class="z-divider "', 'class="z-divider is-hover"')
write('pdf/Divider', 'Kéo vạch chia: trang co giãn theo bề rộng, giữ nguyên dòng đang đọc', W, H, drag_divider())

# ---------- 4. Chọn chữ và highlight ----------
z = 1.25
def over_rv(page, bar, zoom):  # neo thanh vào dòng đầu của đoạn chọn, không chen vào dòng chữ
    return page.replace('<p>Khi <i>y</i> thay đổi', at(bar, zoom, right='64px', dy=-46) + '<p>Khi <i>y</i> thay đổi')  # đặt ngoài <p>: div trong p sẽ làm trình duyệt tự đóng p
SEL = sel(RV)
write('pdf/Select', 'Bôi đen: sáu thao tác hiện ngay trên đoạn chọn', W, H, over_rv(read(marks={'rv': SEL}), selbar(), z))
write('pdf/SelectDark', 'Bôi đen, tối, trang Tối', W, H, over_rv(read('dark', marks={'rv': SEL}), selbar(), z), theme='dark')
M4 = {'defn': 'Cho hai biến ngẫu nhiên rời rạc <i>X</i> và <i>Y</i>. Với mỗi giá trị <i>y</i> có ' + hl('P(<i>Y</i> = <i>y</i>) &gt; 0', 'b') + ', kỳ vọng của <i>X</i> khi biết <i>Y</i> = <i>y</i> là',
      'rv': hl(RV), 'thm': hl(THM, 'g'), 'ex': hl('Xét kết quả lần tung đầu tiên', 'p') + ', ta có'}
write('pdf/HlEdit', 'Nhấn vào một highlight: đổi màu hoặc xóa', W, H, over_rv(read(marks=M4), hlbar(), z))
def nar(): 
    zz = .75
    return app(sidebar(GT, (GT, KV)), [pane(tab(GT, active=True), well(paper_expectation(zoom=zz, marks={'rv': sel(RV)}), paper_next(zoom=zz)), status(zoom=75), True, flex=40), pane(tab(KV,'note',True), note_expectation(), note_status(), flex=60)])
write('pdf/SelectNarrow', 'Pane hẹp hơn 480: thanh chỉ còn icon', 1440, 900, over_rv(nar(), selbar(compact=True), .75))
def dragquote():
    zz = .96
    n = note_expectation(caret=False).replace('<h2>Còn phải làm</h2>', '<div style="height:2px;border-radius:1px;background:var(--accent);margin:4px 0 14px;position:relative"><i style="position:absolute;left:-4px;top:-3px;width:8px;height:8px;border-radius:50%;background:var(--accent)"></i></div><h2>Còn phải làm</h2>')
    g_ = f'<div class="z-ghost" style="left:960px;top:328px;font-weight:400">{icon("quote",16,style="color:var(--kind-pdf)")}<span>Định lý 4.5 (Kỳ vọng toàn phần)…</span><span class="ter t-label">tr. 142</span></div>'
    return app(sidebar(GT, (GT, KV)), [pane(tab(GT, active=True), well(paper_expectation(zoom=zz, marks={'rv': hl(RV), 'thm': sel(THM)}), paper_next(zoom=zz)), status(zoom=96), True, flex=55), pane(tab(KV,'note',True), n, note_status(), flex=45)], g_ + pointer(950, 320))
write('pdf/DragQuote', 'Kéo đoạn chọn sang ghi chú: vạch cho thấy chỗ sẽ chèn', W, H, dragquote())
write('pdf/QuoteDone', 'Trích khi chưa mở ghi chú nào: vẫn ở nguyên trang đang đọc', W, H, read(marks={'rv': hl(RV)}, overlay=f'<div style="position:absolute;left:0;right:0;bottom:42px;display:flex;justify-content:center;z-index:6">{toast("Đã trích vào Kỳ vọng có điều kiện", "Mở")}</div>'))

# ---------- 5. Nhận dạng chữ ----------
def ocrst(n=128, on=False): return stbtn(f'Đang nhận dạng {n}/340', on, ring(n*100/340, 12))
def scanapp(content, st, overlay='', name=DT, ocr=128, foot=None, z_=1.12): return app(sidebar(name, (name,), ocr=ocr, foot=foot), [pane(tab(GT) + tab(name, active=True), content, st, True, overlay=overlay)])
tagrun = pagetag(tag('Đang nhận dạng trang này', '', 'scan-text'), 1.12)
write('pdf/OcrRunning', 'File scan đọc được ngay, trang đang xem được làm trước', W, H, scanapp(well(paper_scan(zoom=1.12, extra=tagrun), readmap=False), status(129, 340, 112, ocrst())))
tip = f'<div class="z-tip" style="position:absolute;left:50%;top:536px;transform:translateX(-50%);z-index:6">{icon("scan-text",14)}Trang này đang được nhận dạng chữ</div>'
selbox = f'<div style="position:absolute;left:62px;right:70px;top:378px;height:54px;background:var(--accent-soft);box-shadow:0 0 0 1px var(--accent)"></div>'
write('pdf/OcrSelect', 'Bôi đen khi chữ chưa sẵn sàng: nói rõ lý do, không im lặng', W, H, scanapp(well(paper_scan(zoom=1.12, extra=tagrun + selbox), readmap=False), status(129, 340, 112, ocrst()), overlay=tip))
P_ = 'position:absolute;left:200px;bottom:32px;z-index:6'
write('pdf/OcrDetail', 'Nhấn vào tiến trình ở thanh dưới', W, H, scanapp(well(paper_scan(zoom=1.12, extra=tagrun), readmap=False), status(129, 340, 112, ocrst(on=True)),
    ocrpop('Đang nhận dạng chữ','128/340 trang',37.6,'Trang nào xong thì tìm, copy và highlight được trang đó. Bạn cứ đọc tiếp.',btn('Tạm dừng',ic='pause'),style=P_)))
fail = ''.join(f'<button class="z-row" style="padding:0 6px"><span class="name">Trang {p}</span><span class="meta">{w}</span></button>' for p, w in [(61,'Ảnh trang bị hỏng'),(203,'Quá 60 giây chưa xong'),(204,'Quá 60 giây chưa xong')])
failtag = pagetag(tag('Chưa nhận dạng được', 'warn', 'triangle-alert') + btn('Thử lại', 'ghost', 'rotate-cw', style='height:24px'), 1.12)
write('pdf/OcrFailed', 'Vài trang lỗi: trang khác vẫn dùng bình thường', W, H, scanapp(well(paper_scan(zoom=1.12, blur=1.5, extra=failtag), readmap=False), status(61, 340, 112, stbtn('3 trang chưa nhận dạng được', True, icon('triangle-alert',12), 'warning')), ocr=None,
    overlay=ocrpop('3 trang chưa nhận dạng được','',None,'337 trang còn lại đã tìm và copy được.',btn('Thử lại 3 trang','primary'),style=P_,extra=f'<div style="display:flex;flex-direction:column;margin:0 -6px">{fail}</div>')))
blurtag = pagetag(ocr_low(), 1.12)
bt = f'<div class="z-tip" style="position:absolute;right:252px;top:84px;z-index:6;height:auto;padding:6px 10px;white-space:normal;width:250px;line-height:18px">Bản scan mờ nên chữ nhận dạng có thể sai. Copy và tìm kiếm trên trang này có thể thiếu.</div>'
write('pdf/OcrLow', 'Bản scan mờ: có nhãn ở góc trang, vẫn bôi đen và trích được', W, H, scanapp(well(paper_scan(zoom=1.12, blur=.8, sel_=True, extra=blurtag), readmap=False), status(84, 340, 112), ocr=None, overlay=bt))
# PDF-15: lớp chữ hỏng
cmp_ = (f'<div style="display:grid;grid-template-columns:auto 1fr;gap:6px 12px;padding:10px 12px;border-radius:6px;background:var(--bg-sunken)"><span class="ter t-label" style="line-height:20px">Chữ trong file</span><span class="sec">Kú väng cã ®iÒu kiÖn</span><span class="ter t-label" style="line-height:20px">Đọc lại được</span><span style="font-weight:500">Kỳ vọng có điều kiện</span></div>')
write('pdf/BrokenText', 'PDF cũ lỗi font: nhìn vẫn đẹp nhưng không tìm được, nên tự nhận dạng lại', W, H, scanapp(well(paper_old(zoom=1.12, extra=pagetag(tag('Đang nhận dạng lại trang này','','scan-text'),1.12)), readmap=False), status(37, 288, 112, stbtn('Đang nhận dạng lại 36/288', True, ring(12.5,12))), name=TK, ocr=None,
    foot=f'<span style="display:inline-flex;align-items:center;gap:6px">{ring(12.5)}Đang nhận dạng lại</span>', overlay=ocrpop('Chữ trong file này bị lỗi font','36/288 trang',12.5,'File dùng font tiếng Việt cũ nên tìm kiếm và copy sẽ ra ký tự lạ. Zbook đang đọc lại chữ từ hình trang. File gốc không bị sửa.',btn('Tạm dừng',ic='pause'),width=372,style=P_,extra=cmp_)))
def lab(t, b): return f'<div style="display:flex;flex-direction:column;gap:10px"><span class="t-label sec">{t}</span>{b}</div>'
grid = ('<div style="padding:40px;display:grid;grid-template-columns:repeat(3,320px);gap:36px 40px;align-items:start">'
    + lab('Đang kiểm tra file', ocrpop('Đang kiểm tra chữ trong file','',None,'Bạn đọc được ngay. Trang nào là ảnh quét sẽ được nhận dạng chữ.',''))
    + lab('Chờ file khác', ocrpop('Đang chờ','340 trang',0,'Đang làm Thống kê nhập môn. Mở file này thì nó được làm trước.',''))
    + lab('Nhường AI', ocrpop('Tạm nghỉ khi AI trả lời','128/340 trang',37.6,'Tự chạy tiếp sau khi AI trả lời xong.',''))
    + lab('Đã tạm dừng', ocrpop('Đã tạm dừng','128/340 trang',37.6,'Phần đã xong vẫn tìm được. 212 trang còn lại chưa tìm được.',btn('Tiếp tục','primary','play')))
    + lab('Chỉ một số trang là ảnh quét', ocrpop('Đang nhận dạng chữ','9/12 trang',75,'File có 12 trang là ảnh quét. Các trang khác đã có chữ sẵn.',btn('Tạm dừng',ic='pause')))
    + lab('Vừa xong', f'<div>{toast("Đã nhận dạng xong Đề thi các năm (scan)")}</div>') + '</div>')
write('pdf/OcrStates', 'Các trạng thái khác của nhận dạng chữ', 1120, 520, grid)

# ---------- 6. Rỗng, đang tải, lỗi ----------
S = (720, 560)
sk = lambda w, h=11, m=14: f'<div style="width:{w};height:{h}px;border-radius:3px;margin-bottom:{m}px;background:color-mix(in srgb,var(--paper-text) 9%,transparent)"></div>'
skel = f'<article class="z-paper" style="zoom:1" aria-label="Đang tải trang 142">{sk("30%",8,34)}{sk("58%",18,22)}{sk("100%")}{sk("94%")}{sk("70%",11,30)}{sk("100%")}{sk("97%")}{sk("100%")}{sk("42%",11,30)}{sk("100%")}{sk("88%")}</article>'
write('pdf/Loading', 'Đang tải trang: khung đúng kích thước, chữ hiện vào đúng chỗ', *S, panebox(tab(GT, active=True), well(skel), status(142, zoom=100)))
cont = f'<button class="z-row" style="height:44px;border-radius:6px;background:var(--bg-raised);box-shadow:inset 0 0 0 1px var(--border-subtle);text-align:left">{kind_icon("pdf")}<span class="name ell">{GT}</span><span class="meta">tr. 142, đọc hôm qua</span></button>'
write('pdf/Empty', 'Chưa mở tài liệu nào', *S, panebox('', center(f'<span class="t-title">Đọc tiếp</span>{cont}<span class="sec" style="margin-top:8px;display:inline-flex;gap:8px;align-items:center">Tìm file khác {kbd("Ctrl","P")}</span>'), blankst))
def pw(err=False): return center(f'{icon("lock",24,style="color:var(--text-secondary)")}<span class="t-title">File này có mật khẩu</span><div style="display:flex;gap:8px;width:300px"><label class="z-field {"is-error" if err else "is-focus"}"><input type="password" aria-label="Mật khẩu" placeholder="Mật khẩu" value="{"12345678" if err else ""}"></label>{btn("Mở","primary",style="height:32px")}</div>' + ('<span style="color:var(--danger)">Mật khẩu chưa đúng, thử lại nhé.</span>' if err else '<span class="sec">Zbook chỉ dùng mật khẩu để mở file trên máy bạn.</span>'))
write('pdf/Password', 'PDF có mật khẩu: nhập ngay trong pane', *S, panebox(tab('Probability notes', active=True), pw(), blankst))
write('pdf/PasswordWrong', 'Sai mật khẩu', *S, panebox(tab('Probability notes', active=True), pw(True), blankst))
write('pdf/Corrupt', 'PDF hỏng', *S, panebox(tab(TK, active=True), pane_msg('file-x','Không mở được file này','File bị cắt cụt, có thể do tải về chưa xong. Thử tải lại file rồi thêm vào project.',btn('Gỡ khỏi project')+btn('Thử mở lại','primary'),'bad'), blankst))
write('pdf/Missing', 'File gốc bị dời hoặc xóa', *S, panebox(tab(BT, active=True), pane_msg('file-question','Không tìm thấy file',f'Lần cuối thấy ở D:\\Hoc\\Xac suat\\bai-tap.pdf. Highlight, ghi chú và tiến độ vẫn còn.',btn('Gỡ khỏi project')+btn('Tìm lại','primary','folder-open'),'warn'), blankst))
write('pdf/NoOutline', 'File không có mục lục', *S, panebox(tab(BG, active=True), col(outline(width=220, body='<div class="sec" style="padding:4px 14px;text-wrap:pretty">File này không có mục lục. Bạn có thể nhấn vào số trang để tới trang cần đọc.</div>'), well(paper_exercise(zoom=.76).replace('<span>Bài tập có lời giải</span><span>23</span>','<span>Bài giảng tuần 5</span><span>38</span>').replace('Tuần 5. Kỳ vọng có điều kiện','Bài luyện cuối buổi'))), status(38, 38, 76, outline_on=True)))

if os.path.exists(os.path.join(ROOT, 'src', 'pdf_proto.py')): exec(open(os.path.join(ROOT, 'src', 'pdf_proto.py'), encoding='utf-8').read())
ROWS = [('Đọc một tài liệu', ['pdf/Reading','pdf/ReadingDark','pdf/Outline','pdf/Jump','pdf/View','pdf/GoTo']),
    ('Chuyển giữa các PDF', ['pdf/Switcher','pdf/TabsMany','pdf/TabMenu']),
    ('Hai tài liệu cạnh nhau', ['pdf/DragTab','pdf/SplitPdf','pdf/SplitPdfDark','pdf/SamePdf','pdf/Divider','pdf/DropOS']),
    ('Bôi đen, highlight và trích', ['pdf/Select','pdf/SelectDark','pdf/HlEdit','pdf/SelectNarrow','pdf/DragQuote','pdf/QuoteDone']),
    ('Nhận dạng chữ và lớp chữ hỏng', ['pdf/OcrRunning','pdf/OcrSelect','pdf/OcrDetail','pdf/OcrFailed','pdf/OcrLow','pdf/BrokenText','pdf/OcrStates']),
    ('Rỗng, đang tải, lỗi', ['pdf/Empty','pdf/Loading','pdf/Password','pdf/PasswordWrong','pdf/Corrupt','pdf/Missing','pdf/NoOutline'])]
if os.path.exists(os.path.join(PROJECT, 'pdf', 'Prototype.dc.html')): ROWS.insert(0, ('Bản chạy thử: bấm Play, bôi đen chữ, đổi tab, mở mục lục', ['pdf/Prototype']))
layout('pdf', ROWS)
