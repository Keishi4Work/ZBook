"""Tab AI học tập. python3 src/ai.py; node src/ai_measure.cjs; python3 src/ai.py (lượt hai dùng chiều cao đã đo)."""
import sys, os; sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from zb import *
GT, KV, BT = 'Giáo trình Xác suất', 'Kỳ vọng có điều kiện', 'Bài tập có lời giải'
PN = 'Probability notes'
v = lambda x: f'<i class="v">{x}</i>'
EXY, EXy, EN, HALF = f'E[{v("X")} | {v("Y")}]', f'E[{v("X")} | {v("Y")} = {v("y")}]', f'E[{v("N")}]', frac(1, 2)
UI = 'font:400 13px/20px var(--font-ui);color:var(--text-primary)'          # thẻ nằm trong trang PDF phải trả lại font UI
sp = lambda t, c='': f'<span class="{c}">{t}</span>'
col = lambda *x, gap=4: f'<div style="display:flex;flex-direction:column;gap:{gap}px;align-items:flex-start">{"".join(x)}</div>'
hz = lambda *x, gap=8, st='': f'<div style="display:flex;align-items:center;gap:{gap}px;flex-wrap:wrap;{st}">{"".join(x)}</div>'
grow = '<span style="flex:1"></span>'
pg = lambda n: chip(f'tr. {n}')                                             # nguồn trong PDF đang mở: chỉ số trang
far = lambda t: chip(t)
quote = lambda t, c='': f'<span style="display:block"><span style="font:400 14px/22px var(--font-read);color:var(--text-secondary)">“{t}”</span>{" " + c if c else ""}</span>'
area = lambda ph, rows=2, val='', lab='Câu trả lời của bạn': f'<textarea class="z-area" rows="{rows}" aria-label="{lab}" placeholder="{ph}">{val}</textarea>'
rule = '<div style="height:1px;background:var(--border-subtle)"></div>'
wait = lambda t: f'<div role="status" class="sec" style="display:flex;align-items:center;gap:8px">{icon("loader-circle",16,"z-spin")}<span>{t}</span></div>'
askline = lambda t, edit=True: f'<div style="display:flex;gap:4px;align-items:flex-start"><span class="sec" style="flex:1">{t}</span>' + (ibtn("pencil-line","Sửa câu hỏi",sm=True,size=14).replace('<button ', '<button style="margin:-2px 0" ') if edit else '') + '</div>'
lone = lambda b: b.replace('<button ', '<button style="margin-left:-8px" ', 1)   # nút chữ đứng một mình: thẳng mép chữ
unread = tag('Chưa đọc')

# ---------- Hỏi: lượt 1 câu gốc + câu dẫn, lượt 2 đổi cách, lượt 3 giải thích một bước ----------
more_ = lambda on=False: ibtn('ellipsis', 'Thêm thao tác', 'is-on' if on else '', sm=True, size=14)
def hoi(body, acts='', on=False, **k): return ai_card('Hỏi', body, acts, right=more_(on), **k)
def menu(first=True, st='position:absolute;top:34px;right:8px;z-index:8'):
    it = lambda ic, t: f'<button class="item" role="menuitem">{icon(ic)}{t}</button>'
    return f'<div class="z-float z-menu" role="menu" aria-label="Thêm thao tác" style="{st}">' + ((it('text-quote', 'Giải thích bước này').replace('class="item"', 'class="item is-on"') + '<hr>') if first else '') + it('flag', 'Đánh dấu còn vướng') + it('copy', 'Copy câu trích') + '</div>'
lead = lambda t: f'<span style="font-weight:500">{t}</span>'                 # câu hỏi dẫn: chỗ duy nhất cần trả lời
wrote = lambda t: col(sp('Bạn đã viết', 't-small ter'), f'<span>{t}</span>', gap=0)
ANS = 'Thử trả lời một câu'
def go(val=''): return btn('Gửi', 'primary' if val else '')
EXPL = 'Giải thích bước này'
QE = quote(f'Xét kết quả lần tung đầu tiên, ta có <span style="white-space:nowrap">E[<i>N</i>] = 1 + {HALF} · E[<i>N</i>]</span>', pg(142))
E_Q1 = 'Nếu lần tung đầu ra sấp, bài toán còn lại khác gì lúc chưa tung?'
E_OFF, E_OFFQ = f'Bạn đã nối đúng {HALF} với trường hợp ra sấp. Nhưng {HALF} là xác suất, chưa phải số lần tung.', f'Nhìn thừa số đứng ngay sau {HALF} trong phương trình: nó đếm cái gì?'
E_NONE, E_NONEQ = 'Tách nhỏ hơn: giả sử bạn vừa tung một lần và ra sấp.', 'Đồng xu có “nhớ” lần tung đó không?'
def h1(**k): return hoi(QE + lead(E_Q1) + area(ANS), go() + btn('Gợi ý thêm', 'ghost'), **k)
def h2(tried='', **k): return hoi((wrote(tried) + rule + f'<span>{E_OFF}</span>' + lead(E_OFFQ) if tried else f'<span>{E_NONE}</span>' + lead(E_NONEQ)) + area(ANS), go() + btn(EXPL, 'ghost'), **k)
STEP_E = sp(f'Bước này: vì sao có {HALF} · {EN}', 't-label sec')
E_3 = f'<span>Các lần tung độc lập, nên sau một lần sấp bạn đứng trước đúng bài toán ban đầu và còn trung bình {EN} lần tung nữa. Việc đó xảy ra với xác suất {HALF}, nên phần đóng góp là {HALF} · {EN}. {pg(142)}</span>'
H3A = btn('Viết lại một câu', '', 'pen-line') + btn('Bỏ qua', 'ghost')
def h3(**k): return hoi(STEP_E + E_3, H3A, **k)
def de(**k): return ai_card('Giải nghĩa', f'<span><strong style="font-weight:600">Biến ngẫu nhiên:</strong> đại lượng có giá trị tùy theo kết quả phép thử. Ở đây {EXY} có giá trị tùy vào {v("Y")}. {pg(142)}</span>', ic='book-a', **k)

# câu tự gõ
Q1, Q2, Q3 = f'{EXy} và {EXY} khác nhau thế nào?', 'Kỳ vọng có điều kiện dùng để dự đoán thế nào?', 'Martingale là gì?'
SRC1, SRC2 = f'kỳ vọng có điều kiện E[<i>X</i> | <i>Y</i>] là một biến ngẫu nhiên', 'nhận giá trị E[<i>X</i> | <i>Y</i> = <i>y</i>] khi <i>Y</i> = <i>y</i>'
SRC0, SRCY = 'kỳ vọng của <i>X</i> khi biết <i>Y</i> = <i>y</i>', 'Khi <i>y</i> thay đổi, giá trị này cũng thay đổi.'
two = lambda *q: '<div style="display:flex;flex-direction:column;gap:8px">' + ''.join(f'<div>{x}</div>' for x in q) + '</div>'
D_1 = two(quote(SRC0, pg(142)), quote(SRC1, pg(142)))
D_Q = f'Ở Ví dụ 4.6, E[{v("X")} | {v("Y")} = 1] bằng 4. Còn {EXY} bằng mấy?'
P_1 = two(quote('đo sai số bằng E[(<i>X</i> − <i>g</i>(<i>Y</i>))²]', f'<span style="display:inline-flex;gap:6px;white-space:nowrap">{pg(171)}{unread}</span>'), quote('sai số trên nhỏ nhất khi <i>g</i>(<i>Y</i>) = E[<i>X</i> | <i>Y</i>]', f'<span style="display:inline-flex;gap:6px;white-space:nowrap">{pg(171)}{unread}</span>'))
P_Q = 'Trong hai câu này, đâu là lời dự đoán, đâu là thước đo độ sai?'
P_2, P_2Q = f'Đúng hướng: trung bình của {v("X")} trong nhóm cùng {v("Y")} chính là {EXY}.', 'Nó tốt nhất theo thước đo nào? Nhìn công thức ngay trên định lý.'
GUESS = f'Lấy trung bình của {v("X")} trong nhóm có cùng {v("Y")}'
P171 = f'<div style="display:flex;align-items:center;gap:8px;width:100%"><span class="ell" style="flex:1;font-weight:500">5.2 Dự đoán bằng kỳ vọng có điều kiện</span>{pg(171)}</div>'
GATE = f'<span>Bạn chưa đọc phần này.</span>{P171}'
GATEA = '<div style="display:flex;flex-direction:column;gap:10px;align-items:flex-start"><div style="display:flex;gap:8px">' + btn('Mở trang 171') + btn('Viết phỏng đoán') + btn('Vẫn hỏi') + '</div><a href="#" class="t-label">Tôi đã học phần này rồi</a></div>'
B_1 = quote(SRC0, pg(142)); B_Q = 'Ở Ví dụ 4.6, biết số chấm là chẵn làm trung bình đổi từ 3,5 thành bao nhiêu?'
ALSO = rule + '<span class="sec">Trang 171 cũng nói về điều này, bạn chưa đọc.</span>'
def ask(body, acts='', m=False, **k): return hoi(body, acts, **k) if m else ai_card('Hỏi', body, acts, **k)

# ---------- Kiểm tra ý hiểu: một dòng trả lời, rồi từng ý theo thứ tự người học viết ----------
said = lambda t: f'<div style="font:600 15px/22px var(--font-ui)">{t}</div>'
off_ = lambda t: f'<span style="text-decoration:underline 2px var(--warning);text-underline-offset:5px">{t}</span>'
fresh = tag('Vừa kiểm lại')
def heads(stack=False): return '' if stack else '<div class="t-small ter" style="display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:20px;margin-bottom:-6px"><span>Bạn viết</span><span>Tài liệu</span></div>'
def idea(k, mine, src='', why='', new=False, stack=False):
    g = 'display:flex;flex-direction:column;gap:2px' if stack else 'display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:2px 20px;align-items:start'
    return (f'<div class="ck" style="display:flex;flex-direction:column;gap:4px"><div style="display:flex;align-items:center;gap:8px">{verdict(k)}{fresh if new else ""}</div>'
            f'<div style="{g}"><span>{mine}</span><span>{src}</span></div>' + (f'<span>{why}</span>' if why else '') + '</div>')
def missing(t): return col(verdict('miss'), f'<span>{t}</span>')
def linkq(t): return col(sp('Nối ý', 't-label sec'), f'<span>{t}</span>', gap=2)
FIX = btn('Sửa và kiểm lại', '', 'pen-line'); DIS = btn('Tôi không đồng ý', 'ghost'); REDO = btn('Kiểm lại', 'primary', kbd_='Ctrl Enter')
W_AVG = f'Khi biết {v("Y")} thì lấy trung bình của {v("X")}'
W_OFF = f'{EXY} là {off_("một con số cố định")}'
WHY = f'“Cố định” chỉ đúng khi đã biết {v("Y")} bằng bao nhiêu. Câu gốc nói về lúc {v("Y")} còn chưa biết.'
I_AVG = lambda **k: idea('match', W_AVG, quote(SRC0, pg(142)), **k)
I_OFF = lambda **k: idea('off', W_OFF, quote(SRC1, pg(142)), WHY, **k)
MISS = missing(f'Nửa sau của câu gốc, từ chữ “nhận giá trị”. {pg(142)}')
L_OFF, L_MISS, L_OK = 'Có 1 chỗ chưa khớp với tài liệu.', 'Phần bạn nói khớp với tài liệu. Còn thiếu 1 ý.', 'Đúng với đoạn này.'
VS = f'Vì sao E[{v("X")} | {v("Y")} = 1] là một con số, còn {EXY} thì không?'
CK = said(L_OFF) + heads() + I_AVG() + I_OFF() + MISS

# ---------- phản hồi nằm ngay trong ghi chú: phẳng, không bóng, không phải nội dung .md ----------
def inline(body, acts='', title='Kiểm tra ý hiểu', out=True):
    return (f'<section class="z-ai" contenteditable="false" aria-label="{title}" style="{UI};width:100%;margin:0 0 20px;background:var(--bg-chrome);border-radius:var(--r-lg);box-shadow:inset 0 0 0 1px var(--border-subtle)">'
            f'<div class="head">{icon("message-square-check",16,style="color:var(--accent)")}<span>{title}</span><span style="flex:1"></span><span class="t-small ter">{"Không lưu vào ghi chú" if out else ""}</span>{ibtn("minus","Thu gọn (Esc)",sm=True,size=14)}</div>'
            f'<div class="body">{body}</div>{f"<div class={chr(34)}acts{chr(34)}>{acts}</div>" if acts else ""}</section>')
FULLQ = 'Kỳ vọng có điều kiện E[X | Y] là một biến ngẫu nhiên, nhận giá trị E[X | Y = y] khi Y = y. '
MINE = f'{W_AVG}. {W_OFF}.'
OK_ = f'{W_AVG}. {v("Y")} ra khác thì kết quả cũng khác, nên {EXY} là đại lượng ngẫu nhiên.'
CAR = '<span class="z-caret"></span>'
def notebit(mine, fb, caret=False, hint=False, w=560):
    m = f'<p class="hint">{CAR}Viết lại bằng lời của bạn</p>' if hint else f'<p>{mine}{CAR if caret else ""}</p>'
    return f'<div class="z-note" style="padding:24px 28px 12px;max-width:none;width:{w}px"><blockquote>{FULLQ}{chip("Giáo trình Xác suất · 142")}</blockquote>{m}{fb}</div>'
def fullnote(mine, fb): return ('<div class="z-note" style="padding-top:24px"><h1>Kỳ vọng có điều kiện</h1><p>Ý chính: biết thêm <i class="v">Y</i> thì mình đoán <i class="v">X</i> sát hơn.</p>'
    f'<blockquote>{FULLQ}{chip("Giáo trình Xác suất · 142")}</blockquote><p>{mine}{CAR}</p>{fb}</div>')

# ---------- trang PDF có thẻ neo ----------
BR = '<span class="z-bracket" style="left:-16px;top:5px;height:calc(100% - 8px)"></span>'
def dot(ic='messages-square', lab='Mở lại thẻ Hỏi', st='left:-46px;top:0'):   # thẻ đã thu: 24 px vùng bấm, nằm ở lề trang
    return f'<button aria-label="{lab}" title="{lab}" style="position:absolute;{st};width:24px;height:24px;display:grid;place-items:center;border-radius:50%;background:var(--bg-raised);color:var(--accent);box-shadow:0 0 0 1px var(--border-control)">{icon(ic,14)}</button>'
def at(card, where):
    p = {'below': 'top:calc(100% + 10px);right:0', 'beside': 'top:-6px;left:calc(100% + 12px)', 'above': 'bottom:calc(100% + 8px);left:50%;transform:translateX(-50%)'}[where]
    return f'<div style="position:absolute;z-index:4;{p};{UI}">{card}</div>'
def wrap(h, start, end, inner):
    i = h.index(start); j = h.index(end, i) + len(end)
    return h[:i] + '<div style="position:relative">' + h[i:j] + inner + '</div>' + h[j:]
TERM = f'{HALF} · E[<i>N</i>],'
def coin(inner, mark=False, sel=False, paper='original', other=''):         # neo vào Ví dụ 4.7
    h = paper_expectation(paper, hl=not sel)
    if sel: h = h.replace('Tung một đồng xu cân đối cho tới khi ra mặt ngửa. Gọi <i>N</i> là số lần tung. Xét kết quả lần tung đầu tiên, ta có', '<span class="sel">Tung một đồng xu cân đối cho tới khi ra mặt ngửa. Gọi <i>N</i> là số lần tung. Xét kết quả lần tung đầu tiên, ta có</span>').replace(f'E[<i>N</i>] = 1 + {TERM}', f'<span class="sel">E[<i>N</i>] = 1 + {TERM}</span>')
    if mark: h = h.replace(TERM, f'<span style="background:var(--accent-soft);box-shadow:0 2px 0 var(--accent);border-radius:2px 2px 0 0;padding:4px 3px">{HALF} · E[<i>N</i>]</span>,')
    h = wrap(h, '<p><strong>Ví dụ 4.7', '</div>', inner)
    return wrap(h, '<p>Khi <i>y</i> thay', '</p>', other) if other else h
def defn(inner, paper='original', rv=None):                                 # neo vào câu “kỳ vọng có điều kiện … là một biến ngẫu nhiên”
    return wrap(paper_expectation(paper, marks={'rv': rv} if rv else None), '<p>Khi <i>y</i> thay', '</p>', inner)
ASKB = ask_btn()
def pst(on=False, **k): return pdf_status(ask_on=on, **{'zoom': 100, **k})
pop = lambda card: f'<div style="position:absolute;left:8px;bottom:34px;z-index:6">{card}</div>'

# ---------- 1. Màn hình chính ----------
def scr_ask1(p): return app(sidebar(GT, (GT,)), [pane(tab(GT, active=True) + tab('Bài giảng tuần 5') + tab(BT, preview=True), well(coin(BR + at(h1(width=328), 'beside'), mark=True, paper=p, other=dot('book-a', 'Mở lại thẻ Giải nghĩa', 'left:-46px;top:27px'))), pst(), True)])
def scr_ck(p): return app(sidebar(KV, (GT,)), [pane(tab(GT, active=True) + tab(BT, preview=True), well(defn(BR, p)), pst(), flex=55), pane(tab(KV, 'note', True), fullnote(MINE, inline(CK, FIX + DIS)), note_status(), True, flex=45)])
def scr_ask(p, card): return app(sidebar(GT, (GT, KV)), [pane(tab(GT, active=True) + tab(BT, preview=True), well(paper_expectation(p)), pst(True), True, flex=55, overlay=pop(card)), pane(tab(KV, 'note', True), note_expectation(caret=False), note_status(), flex=45)])
write('ai/Ask', 'Hỏi: AI trích câu gốc và hỏi một câu dẫn, không trả lời hộ', 1440, 900, scr_ask1('original'))
write('ai/Check', 'Kiểm tra ý hiểu: trả lời thẳng một dòng, rồi so từng ý với câu gốc', 1440, 900, scr_ck('original'))
write('ai/Gate', 'Hỏi về phần chưa đọc: nhắc nhẹ, vẫn hỏi được', 1440, 900, scr_ask('original', ask(askline(Q2) + GATE, GATEA)))
write('ai/AskDark', 'Hỏi, tối', 1440, 900, scr_ask1('dark'), theme='dark')
write('ai/CheckDark', 'Kiểm tra ý hiểu, tối', 1440, 900, scr_ck('dark'), theme='dark')
write('ai/GateDark', 'Hỏi về phần chưa đọc, tối', 1440, 900, scr_ask('dark', ask(askline(Q2) + GATE, GATEA)), theme='dark')

# ---------- 2. Hỏi theo lượt, trong pane hẹp: thẻ nằm dưới đoạn ----------
PW, PH = 652, 640
def pan(path, title, content, shift=0, status=None, w=PW, h=PH, over='', t=None):
    write(path, title, w, h, f'<div style="display:flex;width:100%;height:100%">{pane(t or tab(GT, active=True), well(content, shift=shift, readmap=False), status or pst(), True, overlay=over)}</div>')
S = 340
bar_h = selbar().replace(f'<button class="z-btn ghost ">{icon("messages-square")}', f'<button class="z-btn ghost is-hover">{icon("messages-square")}')
over = lambda c, m: f'<div style="position:relative">{c}{m}</div>'
TRY = f'Còn phải tung thêm {HALF} lần nữa'
pan('ai/H0', '1. Bôi đen đoạn vướng, chọn Hỏi', coin(at(bar_h, 'above'), sel=True), S)
pan('ai/H1', '2. Lượt 1: câu gốc và một câu dẫn. Giải thích nằm trong menu', coin(BR + at(over(h1(on=True), menu()), 'below'), mark=True), S)
pan('ai/H2', '3a. Lượt 2, đã viết thử: chỗ đúng, chỗ lệch, gợi bước kế', coin(BR + at(h2(TRY), 'below'), mark=True), S)
pan('ai/H3', '3b. Lượt 2, chưa viết gì: tách câu hỏi nhỏ hơn', coin(BR + at(h2(), 'below'), mark=True), S)
pan('ai/H6', '4a. Tự trả lời được: xác nhận bằng câu gốc, mời viết lại', coin(BR + at(hoi(wrote(f'Lại cần {EN} lần nữa, y như lúc đầu') + rule + col(verdict('match'), QE), H3A), 'below'), mark=True), S)
pan('ai/H4', '4b. Giải thích bước này: chỉ bước đang vướng, có nguồn', coin(BR + at(h3(), 'below'), mark=True), S)
pan('ai/H5', '5. Esc: thẻ thu thành chấm ở lề, đọc tiếp đúng dòng', coin(dot()), S)

EX = '<p><strong>Bài 5.2.'
def exer(inner): return wrap(paper_exercise(), EX, '</p>', inner)
exst = pst(page=23, total=156); ext = tab(BT, active=True)
S6 = frac(1, 6)
pan('ai/X1', 'Bài tập, lượt 1: chỉ vào đề bài, không lộ đáp án', exer(BR + at(hoi(quote('xét kết quả lần gieo đầu tiên', pg(23)) + lead('Lần gieo đầu có mấy trường hợp, và trường hợp nào kết thúc ngay?') + area(ANS), go() + btn('Gợi ý thêm', 'ghost')), 'below')), 0, exst, t=ext)
pan('ai/X2', 'Bài tập, giải thích: mỗi lần một bước, không giải hộ cả bài', exer(BR + at(hoi(col(sp('Bước này: chia theo lần gieo đầu', 't-label sec'), f'<span>Ra mặt 6 với xác suất {S6}: dừng sau 1 lần gieo. Ra mặt khác với xác suất {frac(5,6)}: đã mất 1 lần, và phần còn lại giống hệt bài toán ban đầu. Cách làm này giống Ví dụ 4.7. {far("Giáo trình · 142")}</span>', gap=10) + lead('Thử viết phương trình cho số lần gieo trung bình.') + area('Viết phương trình của bạn'), go() + btn('Giải thích bước sau', 'ghost')), 'below')), 0, exst, t=ext)

# ---------- 3. Giải nghĩa, vị trí thẻ ----------
TERMSEL = SRC1.replace('biến ngẫu nhiên', '<span class="sel">biến ngẫu nhiên</span>') + ', ' + SRC2
pan('ai/D1', 'Giải nghĩa: trả lời ngay, không hỏi ngược', defn(BR + at(de(), 'below'), rv=TERMSEL), 120)
nar = 392
def narrow(path, title, card, h=640):
    write(path, title, nar, h, f'<div style="display:flex;width:100%;height:100%"><section class="z-pane is-focused" style="flex:1"><div class="z-tabs">{tab(GT, active=True)}</div><div class="z-content">{well(coin(BR, mark=True).replace("zoom:1;left:20px", "zoom:1.667;left:2px").replace("width:612px;zoom:1", "width:612px;zoom:.6"), readmap=False, shift=150)}</div>'
          f'<div style="background:var(--bg-raised);box-shadow:0 -1px 0 var(--border-subtle),var(--shadow-float);position:relative;z-index:2">{card}</div>{pdf_status(zoom=60)}</section></div>')
narrow('ai/Narrow', 'Pane dưới 480 px: thẻ dính đáy, không che đoạn', h1(width=nar).replace('z-float z-ai', 'z-ai'))

# PDF hai cột: neo theo cột của đoạn, không theo trang. Thẻ nằm dưới đoạn, đúng bề rộng cột nên cột kia vẫn đọc được.
def two_col(zoom=1.25):
    X, N_ = '<i>X</i>', '<i>N</i>'
    card = hoi(quote('Each spends <i>X</i><sub style="font-size:.65em">i</sub>, independent of <i>N</i>', pg(47)) + lead('Thử cố định <i>N</i> = <i>n</i>: kỳ vọng của tổng lúc đó là bao nhiêu?') + area(ANS), go() + btn('Gợi ý thêm', 'ghost'), width=round(232 * zoom))
    src = f'<p style="margin:0"><strong>Example 5.</strong> A shop has a random number {N_} of customers per day. Each spends {X}<sub style="font-size:.65em">i</sub>, independent of {N_} and with the same mean. What is the expected daily total E[<i>X</i><sub style="font-size:.65em">1</sub> + ⋯ + <i>X</i><sub style="font-size:.65em"><i>N</i></sub>]?</p>'
    left = (f'<p><strong>3.2 Iterated expectation.</strong> Conditioning is often the easiest route to a mean. We first fix one variable, average, and then average again.</p><div class="eq" style="font-size:13px"><span>E[{X}] = E[E[{X} | {N_}]].</span></div>'
            f'<div style="position:relative">{BR.replace("left:-16px", "left:-12px")}{src}<div style="position:absolute;z-index:4;top:calc(100% + 8px);left:0;zoom:{1/zoom};{UI}">{card}</div></div>'
            f'<p style="margin-top:12px">Given {N_} = <i>n</i>, the total is a sum of <i>n</i> terms, so its conditional mean is <i>n</i> E[{X}]. Averaging over {N_} gives E[{N_}] E[{X}]. This is known as Wald’s identity.</p>')
    right = (f'<p>The same idea applies to waiting times. Condition on the outcome of the first trial and write an equation for the unknown mean.</p><p><strong>Example 6.</strong> Let {N_} be the number of rolls until a six appears. With probability 1/6 we stop after one roll. Otherwise one roll is spent and the problem starts again.</p>'
             f'<div class="eq" style="font-size:13px"><span>E[{N_}] = 1 + {frac(5,6)} E[{N_}],</span></div><p>so E[{N_}] = 6. No infinite series is needed.</p><p><strong>Exercise 4.</strong> Find the expected number of rolls until two sixes appear in a row.</p><p><strong>Exercise 5.</strong> Repeat Exercise 4 for a biased coin with success probability <i>p</i>.</p>')
    return (f'<article class="z-paper" data-paper="original" style="zoom:{zoom};padding:52px 62px;font-size:13px;line-height:20px"><div class="run"><span>Probability notes</span><span>47</span></div>'
            f'<div style="display:grid;grid-template-columns:232px 232px;gap:24px;align-items:start"><div>{left}</div><div>{right}</div></div></article>')
write('ai/TwoCol', 'PDF hai cột: thẻ nằm dưới đoạn, rộng bằng cột', 1440, 900, app(sidebar(PN, (PN,)), [pane(tab(GT) + tab(PN, active=True), well(two_col(), readmap=False), pst(page=47, total=212, zoom=125), True)]))

# ---------- 4. Thẻ và ghi chú rời: chiều cao đo tự động ----------
HF = os.path.join(ROOT, 'src', 'ai-heights.json'); H = json.load(open(HF)) if os.path.exists(HF) else {}
def auto(path, title, body, w=408, pad=24, bg='var(--bg-sunken)'):
    write(path, title, w, H.get(path, 300), f'<div data-auto style="padding:{pad}px">{body}</div>', bg=bg)
def nb(path, title, *a, **k): auto(path, title, notebit(*a, **k), 560, 0, 'var(--bg-surface)')

# Kiểm tra ý hiểu
FIXED = f'{W_AVG}. {EXY} là đại lượng ngẫu nhiên, tùy {v("Y")} ra gì'
nb('ai/K0', '1. Sau khi trích: mời viết, không ép', '', '', hint=True)
nb('ai/K1', '2. Đang so với đoạn gốc', MINE.replace(off_('một con số cố định'), 'một con số cố định'), inline(wait('Đang so với đoạn gốc…'), btn('Dừng')), caret=True)
nb('ai/K2', '3. Bấm Sửa và kiểm lại: con trỏ về đúng cụm lệch', MINE.replace('một con số cố định', '<span class="sel">một con số cố định</span>'), inline(CK, REDO))
nb('ai/K3', '4. Chỉ phần vừa sửa được kiểm lại', FIXED + '.', inline(said(L_MISS) + heads() + I_AVG() + idea('match', f'{EXY} là đại lượng ngẫu nhiên, tùy {v("Y")} ra gì', quote(SRC1, pg(142)), new=True) + MISS, FIX), caret=True)
nb('ai/K4', '5. Mọi ý khớp, đủ ý chính, hai lần kiểm giống nhau', FIXED + f': {v("Y")} = {v("y")} thì nó bằng {EXy}.', inline(said(L_OK) + heads() + I_AVG() + idea('match', f'{EXY} là đại lượng ngẫu nhiên, tùy {v("Y")} ra gì', quote(SRC1, pg(142))) + idea('match', f'{v("Y")} = {v("y")} thì nó bằng {EXy}', quote(SRC2, pg(142)), new=True) + rule + linkq(VS)))
EXTRA_ = 'Nó luôn nằm giữa giá trị nhỏ nhất và lớn nhất của <i class="v">X</i>'
nb('ai/K5', 'Ý tự thêm mà tài liệu không nói: không coi là sai', f'{FIXED}. {EXTRA_}.', inline(said('Phần tài liệu có nói thì khớp. 1 ý không có trong đoạn này.') + heads() + I_AVG() + idea('match', f'{EXY} là đại lượng ngẫu nhiên, tùy {v("Y")} ra gì', quote(SRC1, pg(142))) + idea('none', EXTRA_, '<span class="sec">Có thể vẫn đúng, chỉ là đoạn này không nói.</span>') + MISS, FIX))
nb('ai/K12', 'Mọi ý đều nằm ngoài đoạn', f'{EXTRA_}.', inline(said('Đoạn này không nói về các ý của bạn.') + heads() + idea('none', EXTRA_, '<span class="sec">Có thể vẫn đúng, chỉ là đoạn này không nói.</span>') + MISS, FIX))
nb('ai/K13', 'Khớp, nhưng chưa biết có thiếu ý không', FIXED + '.', inline(said('Phần bạn nói khớp với tài liệu. Mình chưa chắc có thiếu ý nào không.') + heads() + I_AVG() + idea('match', f'{EXY} là đại lượng ngẫu nhiên, tùy {v("Y")} ra gì', quote(SRC1, pg(142))) + col(sp('Tự so với cả câu', 't-label sec'), quote(SRC1 + ', ' + SRC2, pg(142))), FIX))
VAG = f'{EXY} gom {v("X")} lại theo từng nhóm của {v("Y")}'
nb('ai/K6', 'Hai lần kiểm khác nhau: nói rõ chưa chắc ý nào', f'{W_AVG}. {VAG}.', inline(said('Mình chắc 1 ý, còn 1 ý chưa chắc.') + heads() + I_AVG() + idea('unsure', VAG, quote(SRC1, pg(142)), 'Mình chưa phân định được ý này. Bạn so hai câu trên nhé.') , FIX))
nb('ai/K7', 'Không kiểm được: đặt câu gốc cạnh lời của mình', f'Kiểu như trung bình mà có thêm {v("Y")}.', inline(said('Mình chưa đủ căn cứ để trả lời. Đây là câu gốc để bạn so.') + heads() + f'<div style="display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:20px"><span>Kiểu như trung bình mà có thêm {v("Y")}</span><span>{quote(SRC1 + ", " + SRC2, pg(142))}</span></div>', FIX))
nb('ai/K8', 'Tôi không đồng ý: đọc lại nguồn, đổi hay giữ đều theo câu gốc', MINE, inline(said('Đã đọc lại trang 142. Ý này vẫn chưa khớp.') + col(sp('Lý do của bạn', 't-small ter'), f'<span>{EXY} tính ra được một số mà.</span>', gap=0) + heads() + idea('off', W_OFF, quote(SRC1, pg(142)), f'Con số bạn tính ra là {EXy}, khi đã biết {v("Y")} bằng bao nhiêu. {pg(142)}'), FIX + btn('Bỏ qua ý này', 'ghost')))
nb('ai/K9', 'Gần như chép nguyên văn: nhắc ngay, chưa gọi AI', f'Kỳ vọng có điều kiện là một biến ngẫu nhiên, nhận giá trị {EXy} khi {v("Y")} = {v("y")}.', inline('<span>Câu này gần giống nguyên văn. Thử nói bằng lời của bạn.</span>', lone(btn('Vẫn kiểm tra', 'ghost'))))
CKC = dict(ic='message-square-check')
pan('ai/K10', 'Gọi từ PDF khi chưa mở ghi chú: viết ngay trong thẻ', defn(BR + at(ai_card('Kiểm tra ý hiểu', '<span>Bạn hiểu đoạn này thế nào?</span>' + area('Viết bằng lời của bạn', 3, 'Khi biết Y thì lấy trung bình của X. E[X | Y] là một con số cố định.') + f'<label style="display:flex;align-items:center;gap:8px">{check(True)}<span>Lưu lời của bạn vào ghi chú</span></label>', btn('Kiểm tra', 'primary', kbd_='Ctrl Enter'), **CKC), 'below')), 120)
pan('ai/K11', 'Phản hồi trong thẻ: cùng thứ tự, xếp dọc', defn(BR + at(ai_card('Kiểm tra ý hiểu', said(L_OFF) + I_AVG(stack=True) + I_OFF(stack=True) + MISS, FIX + DIS, **CKC), 'below')), 165)

# Hỏi bằng câu tự gõ
fld = lambda val='', ph='Hỏi về tài liệu trong project': f'<label class="z-field is-focus"><input aria-label="Câu hỏi" placeholder="{ph}" value="{val}">{ibtn("arrow-up","Gửi câu hỏi (Enter)",sm=True,size=14)}</label>'
G1 = go() + btn('Gợi ý thêm', 'ghost'); G2 = go() + btn(EXPL, 'ghost')
auto('ai/Q0', 'Ctrl J khi đang chọn một đoạn', ask(col(sp('Về đoạn đang chọn', 't-small ter'), quote(SRC1 + '…'), gap=2) + fld()))
auto('ai/Q1', 'Trang đã đọc: vào thẳng lượt 1', ask(askline(Q1) + D_1 + lead(D_Q) + area(ANS), G1, True))
auto('ai/Q2', 'Câu tra cứu: câu trích đã là câu trả lời', ask(askline('Định nghĩa kỳ vọng có điều kiện ở đâu?') + quote('Với mỗi giá trị <i>y</i> có P(<i>Y</i> = <i>y</i>) &gt; 0, kỳ vọng của <i>X</i> khi biết <i>Y</i> = <i>y</i> là…', pg(142)) + lead('Trong công thức ở đó, cái gì được lấy trung bình, và trọng số là gì?') + area(ANS), G1, True))
auto('ai/Q3', 'Phần chưa đọc, bấm Vẫn hỏi: vào lượt 1, không ra lời giải', ask(askline(Q2) + P_1 + lead(P_Q) + area(ANS), G1, True))
auto('ai/Q4', 'Phần chưa đọc, bấm Viết phỏng đoán', ask(askline(Q2) + col(sp('Phỏng đoán của bạn', 't-label sec')) + fld('Lấy trung bình của X trong nhóm có cùng Y').replace(ibtn("arrow-up","Gửi câu hỏi (Enter)",sm=True,size=14), '').replace('aria-label="Câu hỏi"', 'aria-label="Phỏng đoán của bạn"'), btn('Gửi', 'primary') + btn('Bỏ qua, vẫn hỏi', 'ghost')))
auto('ai/Q5', 'Phỏng đoán tính là một lần thử: vào lượt 2', ask(askline(Q2) + wrote(GUESS) + rule + f'<span>{P_2} {pg(171)} {unread}</span>' + lead(P_2Q) + area(ANS), G2, True))
auto('ai/Q6', 'Có ở cả phần đã đọc và chưa đọc', ask(askline('Kỳ vọng có điều kiện cho biết điều gì?') + B_1 + lead(B_Q) + area(ANS) + hz(go(), btn('Gợi ý thêm', 'ghost')) + ALSO, btn('Mở trang 171') + btn('Viết phỏng đoán') + btn('Vẫn hỏi'), True))
auto('ai/Q7', 'Không có trong tài liệu', ask(askline(Q3) + '<span>Không thấy trong tài liệu của project.</span><span class="sec">Còn 212 trang đang nhận dạng chữ, chưa tìm được trong đó.</span>', btn('Tìm “martingale”', '', 'search')))
ol = lambda t, p: f'<div style="display:flex;align-items:center;gap:8px;width:100%"><span class="ell" style="flex:1">{t}</span>{pg(p)}</div>'
auto('ai/Q8', 'Nhờ tóm tắt: dàn ý trước, vẫn tóm tắt được', ask(askline('Tóm tắt mục 4.3') + '<div style="display:flex;flex-direction:column;gap:6px">' + ol('Định nghĩa cho biến rời rạc', 142) + ol('Định lý kỳ vọng toàn phần', 142) + ol('Tính bằng lần thử đầu tiên', 142) + '</div>' + lead('Theo bạn, ý chính của mục này là gì?') + area('Viết ý chính trong một câu'), go() + btn('Vẫn tóm tắt', 'ghost'), True))

# Trạng thái của AI
mdl = lambda n, d, on, t='': f'<label style="display:flex;gap:10px;align-items:flex-start"><span style="flex:none;margin-top:2px;width:16px;height:16px;border-radius:50%;box-shadow:inset 0 0 0 {"5px var(--accent)" if on else "1.5px var(--border-control)"}"></span><span style="display:flex;flex-direction:column"><span style="display:flex;gap:8px;align-items:center;font-weight:500">{n}{t}</span><span class="sec t-label num">{d}</span></span></label>'
auto('ai/S1', 'Chưa có model', ai_card('Hỏi', '<span>Cần một model AI trên máy này. Tải một lần, sau đó chạy không cần mạng.</span><div role="radiogroup" aria-label="Chọn model" style="display:flex;flex-direction:column;gap:10px">' + mdl('Bonsai 2 9B', 'Tải 2,6 GB. Chạy trọn trên GPU 4 GB', True, tag('Nên dùng')) + mdl('Bolt E4B', 'Tải 6,2 GB. Chạy một phần trên CPU', False) + '</div>', btn('Tải 2,6 GB', 'primary', 'download') + btn('Chọn file có sẵn', 'ghost', 'folder-open')))
auto('ai/S2', 'Đang tải model', ai_card('Hỏi', '<div style="display:flex;justify-content:space-between" class="num"><span>Đang tải Bonsai 2 9B</span><span class="sec">1,1 / 2,6 GB</span></div>' + progress(42) + '<span class="sec">Bạn cứ đọc tiếp. Mất mạng thì lần sau tải tiếp từ chỗ này.</span>', btn('Tạm dừng', '', 'pause')))
auto('ai/S3', 'Đang khởi động: câu hỏi được giữ', ask(askline(Q1, False) + wait('Đang khởi động AI…'), btn('Dừng')))
auto('ai/S4', 'Đang tìm nguồn', ask(askline(Q1, False) + wait('Đang tìm trong trang đã đọc…'), btn('Dừng')))
auto('ai/S5', 'Câu trích hiện ngay khi tìm thấy, câu dẫn đến sau', ask(askline(Q1, False) + D_1 + wait('Đang soạn câu dẫn…'), btn('Dừng')))
auto('ai/S6', 'Lời dẫn không khớp nguồn sau một lần thử lại', ask(askline(Q1) + col(verdict('unsure'), '<span>Mình chưa có lời dẫn khớp với tài liệu. Bạn đọc thẳng hai đoạn này:</span>') + '<div style="display:flex;flex-direction:column;gap:10px">' + col(quote(SRC1 + '…', pg(142)), gap=2) + col(quote('Khi <i>y</i> thay đổi, giá trị này cũng thay đổi.', pg(142)), gap=2) + '</div>'))
auto('ai/S7', 'Thiếu VRAM: vẫn chạy, báo sẽ chậm hơn', ask(askline(Q1, False) + wait('Đang tìm trong trang đã đọc…'), btn('Dừng')).replace('<div class="body">', '<div style="display:flex;gap:8px;padding:8px 12px;background:var(--warning-soft)" class="t-label">' + icon('gauge', 16, style='color:var(--warning)') + '<span>GPU đang thiếu bộ nhớ, AI sẽ chậm hơn</span></div><div class="body">'))
auto('ai/S8', 'AI dừng nhiều lần liên tiếp', ask(askline(Q1) + f'<div style="display:flex;gap:8px">{icon("power",16,style="margin-top:2px;color:var(--text-secondary)")}<span>AI đang tắt. Đã tự khởi động lại 2 lần mà chưa được. Câu hỏi của bạn vẫn còn đây.</span></div>', btn('Thử lại', '', 'rotate-cw') + btn('Cài đặt AI', 'ghost')))
bar = selbar()
dis = re.sub(r'<button class="z-(btn|ibtn)', r'<button disabled class="z-\1', bar)
auto('ai/S9', 'Trang chưa nhận dạng xong: nút mờ kèm lý do', col(f'<span class="z-tip">{icon("scan-text",14)}Trang này đang được nhận dạng chữ</span>', dis, gap=6), 600)
noai = f'<div class="z-float z-selbar" role="toolbar" aria-label="Thao tác với đoạn chọn">' + bar[bar.index('<button class="z-ibtn" aria-label="Highlight'):bar.index(f'<button class="z-btn ghost ">{icon("book-a")}')] + bar[bar.index('<span class="sep">'):]
auto('ai/S10', 'Người dùng tắt AI: nút AI biến mất', noai, 408)

exec(open(os.path.join(ROOT, 'src', 'ai_prototype.py'), encoding='utf-8').read())
R = lambda p, a, b: [f'ai/{p}{n}' for n in range(a, b + 1)]
layout('ai', [('AI học tập: Hỏi và Kiểm tra ý hiểu là hai việc chính', ['ai/Ask', 'ai/Check', 'ai/Gate']),
  ('Bản chạy thử và theme tối', ['ai/Prototype', 'ai/AskDark', 'ai/CheckDark', 'ai/GateDark']),
  ('Hỏi: dẫn từng lượt, chỉ giải thích khi người học mở', R('H', 0, 3) + ['ai/H6', 'ai/H4', 'ai/H5']),
  ('Kiểm tra ý hiểu: “Mình hiểu thế này, đúng không?”', R('K', 0, 4)),
  ('Kiểm tra ý hiểu: các câu trả lời khác', ['ai/K5', 'ai/K12', 'ai/K6', 'ai/K13'] + R('K', 7, 11)),
  ('Hỏi bằng câu tự gõ (Ctrl J)', R('Q', 0, 8)),
  ('Hỏi với bài tập, PDF hai cột, pane hẹp; Giải nghĩa', ['ai/X1', 'ai/X2', 'ai/D1', 'ai/Narrow', 'ai/TwoCol']),
  ('Trạng thái của AI', R('S', 1, 10))])
