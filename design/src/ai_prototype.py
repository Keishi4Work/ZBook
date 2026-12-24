# Chạy từ ai.py. Bản bấm thử của ba thao tác AI. Phản hồi là mẫu, chọn bằng luật từ khóa, không có model.
def P(s): return '{{ ' + s + ' }}'
def on(html_, fn, ev='onClick'): return html_.replace('<button ', f'<button {ev}="{P(fn)}" ', 1)
def iff(k, b, d='false'): return f'<sc-if value="{P(k)}" hint-placeholder-val="{P(d)}">{b}</sc-if>'
def fold(card, fn='fold'): return re.sub(r'<button (class="z-ibtn sm[^>]*aria-label="Thu)', f'<button onClick="{P(fn)}" \\1', card)
def typ(html_, val, fn, key=None, ref=None): # nối textarea hoặc input vào state
    return re.sub(r'<(textarea|input) ', lambda m: f'<{m[1]} value="{P(val)}" onChange="{P(fn)}" ' + (f'onKeyDown="{P(key)}" ' if key else '') + (f'ref="{P(ref)}" ' if ref else ''), re.sub(r' value="[^"{]*"', '', html_), count=1)
DEF = {'R': f'<span><strong style="font-weight:600">Biến ngẫu nhiên:</strong> đại lượng có giá trị tùy theo kết quả phép thử. Ở đây {EXY} có giá trị tùy vào {v("Y")}. {pg(142)}</span>',
       'E': f'<span><strong style="font-weight:600">{EN}:</strong> số lần tung trung bình cho tới khi ra mặt ngửa. {pg(142)}</span>'}
A1 = f'<span>{EXy} là một số, tính cho một giá trị {v("y")} cụ thể. {pg(142)}</span>'
A2 = f'<span>{EXY} là biến ngẫu nhiên, nhận các số đó tùy theo {v("Y")}. {pg(142)}</span>'
QR = quote(SRC1, pg(142))
# mỗi chủ đề: l1 = (câu trích, câu dẫn); none/on/off = lượt 2; done = câu gốc xác nhận; l3 = (tên bước, giải thích)
TOPIC = {
 'E': dict(l1=(QE, E_Q1), none=(E_NONE, E_NONEQ), off=(E_OFF, E_OFFQ), on=('Đúng hướng: ra sấp thì mọi thứ trở lại như lúc chưa tung.', 'Vậy từ đó còn cần trung bình bao nhiêu lần tung? Dùng ký hiệu trong sách.'), done=QE, l3=(STEP_E, E_3)),
 'R': dict(l1=(quote(SRCY, pg(142)), f'Khi {v("Y")} chưa ra kết quả nào, bạn đã tính được {EXY} bằng bao nhiêu chưa?'), none=(f'Thử với Ví dụ 4.6, nơi {v("Y")} chỉ là 0 hoặc 1.', f'{EXY} có thể bằng những số nào?'),
   off=(f'Bạn đang tính khi đã biết {v("Y")}. Câu này nói về lúc {v("Y")} chưa biết.', f'Ở Ví dụ 4.6, {EXY} có thể bằng những số nào?'), on=(f'Đúng hướng: chưa biết {v("Y")} thì chưa có một con số.', 'Ở Ví dụ 4.6, nó có thể bằng những số nào?'), done=QR,
   l3=(sp(f'Bước này: vì sao {EXY} là biến ngẫu nhiên', 't-label sec'), f'<span>{EXy} là một số, vì {v("y")} đã cố định. Khi chưa biết {v("Y")}, số đó còn tùy {v("Y")} ra gì. Ở Ví dụ 4.6, nó bằng 4 hoặc 3, mỗi giá trị có xác suất {HALF}. {pg(142)}</span>')),
 'D': dict(l1=(D_1, D_Q), none=(f'Tách nhỏ hơn: {v("Y")} trong ví dụ này chỉ là 0 hoặc 1.', f'Với mỗi giá trị đó, trung bình của {v("X")} là bao nhiêu?'), off=('4 là kết quả khi đã biết số chấm chẵn.', f'Khi chưa biết {v("Y")}, còn có thể ra số nào khác?'),
   on=(f'Đúng hướng: chưa biết {v("Y")} thì chưa chốt được một số.', f'Hai số có thể ra là gì, và khi nào ra mỗi số?'), done=QR, l3=(sp('Bước này: hai ký hiệu khác nhau ở đâu', 't-label sec'), A1 + A2)),
 'P': dict(l1=(P_1, P_Q), none=('Thử với Ví dụ 4.6: bạn biết số chấm là chẵn.', f'Bạn đoán {v("X")} bằng bao nhiêu để ít sai nhất?'), off=('Mình chưa thấy ý này trong đoạn gốc.', 'Nhìn công thức ngay trên định lý: nó đo cái gì?'), on=(P_2 + ' ' + pg(171), P_2Q), done=quote('đo sai số bằng E[(<i>X</i> − <i>g</i>(<i>Y</i>))²]', pg(171)),
   l3=(sp('Bước này: dự đoán tốt nhất nghĩa là gì', 't-label sec'), f'<span>{EXY} là dự đoán của {v("X")} dựa trên {v("Y")} có sai số bình phương trung bình nhỏ nhất. {pg(171)}</span>')),
 'B': dict(l1=(B_1, B_Q), none=('Tách nhỏ hơn: các số chấm chẵn là 2, 4 và 6.', 'Trung bình của ba số đó là bao nhiêu?'), off=('3,5 là trung bình khi chưa biết gì.', 'Chỉ còn 2, 4 và 6 thì trung bình là bao nhiêu?'), on=('Đúng hướng: biết thêm thì trung bình đổi.', f'Vậy {EXy} tính trên những kết quả nào?'), done=B_1,
   l3=(sp('Bước này: biết thêm thì trung bình đổi thế nào', 't-label sec'), f'<span>Biết số chấm chẵn thì chỉ còn 2, 4, 6, nên trung bình là 4 thay vì 3,5. Kỳ vọng có điều kiện là trung bình sau khi đã biết thêm. {pg(142)}</span>'))}
def ladder(k, pre='', extra=''):
    """Thang Hỏi, dùng chung cho đoạn bôi đen và câu tự gõ."""
    T, c = TOPIC[k], f'c{k}.'
    ta = typ(area(ANS, 2), c + 'val', c + 'set', c + 'key', 'focusRef')
    sendb = on(btn('Gửi'), c + 'send').replace('class="z-btn  "', f'class="{P(c + "sendCls")}"'); ex = on(btn(EXPL, 'ghost'), c + 'explain')
    mine = wrote(P(c + 'last')) + rule
    mn = lambda full: iff(c + 'menu', menu(full).replace('<button class="item is-on"', f'<button onClick="{P(c + "explain")}" class="item"').replace(f'<button class="item" role="menuitem">{icon("flag")}Đánh dấu còn vướng', f'<button onClick="{P(c + "flag")}" class="item" role="menuitem">{icon("flag")}{P(c + "flagT")}').replace('<button class="item" role="menuitem">', f'<button onClick="{P(c + "copy")}" class="item" role="menuitem">'))
    def card(body, acts, full=False):
        h = fold(hoi(pre + body, acts)).replace('<button class="z-ibtn sm', f'<button onClick="{P(c + "more")}" class="z-ibtn sm', 1)
        return f'<div style="position:relative;{UI}">{h}{mn(full)}</div>'
    t2 = lambda m: iff(c + m, f'<span>{T[m][0]}</span>' + lead(T[m][1]))
    two_ = iff(c + 'tried', mine) + t2('none') + t2('on') + t2('off') + iff(c + 'other', '<span>Mình chưa thấy ý này trong đoạn gốc.</span>' + lead(T['none'][1])) + ta
    g1 = sendb + on(btn('Gợi ý thêm', 'ghost'), c + 'more2')
    bodies = {'l1': (T['l1'][0] + lead(T['l1'][1]) + ta + (f'<div style="display:flex;gap:8px">{g1}</div>' + extra if extra else ''), '' if extra else g1, True), 'l2': (two_, sendb + ex),
      'done': (mine + col(verdict('match'), T['done']), on(btn('Viết lại một câu', '', 'pen-line'), c + 'rewrite') + on(btn('Bỏ qua', 'ghost'), 'fold')),
      'miss': (mine + '<span>Ý này chưa khớp với câu gốc:</span>' + T['done'], on(btn(EXPL), c + 'explain') + on(btn('Thử lại', 'ghost'), c + 'retry')),
      'l3': (T['l3'][0] + T['l3'][1], on(btn('Viết lại một câu', '', 'pen-line'), c + 'rewrite') + on(btn('Bỏ qua', 'ghost'), 'fold'))}
    return ''.join(iff(c + n, card(*b)) for n, b in bodies.items())
def cards(k):
    c = f'c{k}.'; wrapc = lambda n, b: iff(c + n, f'<div style="{UI}">{fold(b)}</div>')
    return ladder(k) + wrapc('load', ai_card('Hỏi', wait('Đang đọc đoạn này…'), on(btn('Dừng'), 'fold'))) + wrapc('def', ai_card('Giải nghĩa', DEF[k], ic='book-a'))
def bar_(k):
    b = selbar()
    for lab, fn in [('Highlight vàng', 'hl')]: b = b.replace(f'<button class="z-ibtn" aria-label="{lab}"', f'<button onClick="{P(fn)}" class="z-ibtn" aria-label="{lab}"')
    for ic_, fn in [('quote', 'quote'), ('book-a', 'define'), ('messages-square', 'unstick'), ('message-square-check', 'check')]:
        b = b.replace(f'<button class="z-btn ghost ">{icon(ic_)}', f'<button onClick="{P(fn)}" class="z-btn ghost ">{icon(ic_)}')
    b = b.replace('<button class="z-ibtn  " aria-label="Copy', f'<button onClick="{P("copy")}" class="z-ibtn  " aria-label="Copy')
    return iff(f'c{k}.bar', f'<div style="position:absolute;z-index:5;bottom:calc(100% + 8px);left:50%;transform:translateX(-50%);{UI}">{b}</div>')
def anchor(k):
    return (iff(f'c{k}.brace', BR) + ''.join(iff(f'c{k}.{n}', dot(i, t).replace('<button ', f'<button onClick="{P(f"c{k}.reopen")}" ')) for n, i, t in [('dotU', 'messages-square', 'Mở lại thẻ Hỏi'), ('dotD', 'book-a', 'Mở lại thẻ Giải nghĩa')])
            + bar_(k) + iff(f'c{k}.open', f'<div style="position:absolute;z-index:4;top:calc(100% + 10px);right:0">{cards(k)}</div>'))
def hot(k, t): return f'<span role="button" tabindex="0" class="{P(f"cls{k}")}" style="cursor:text" onClick="{P(f"pick{k}")}" onKeyDown="{P(f"key{k}")}">{t}</span>'
pp = paper_expectation(marks={'rv': hot('R', SRC1.replace('biến ngẫu nhiên', hot('T', 'biến ngẫu nhiên')) + ', ' + SRC2)}, quoted=False)
pp = pp.replace('Tung một đồng xu cân đối cho tới khi ra mặt ngửa. Gọi <i>N</i> là số lần tung. Xét kết quả lần tung đầu tiên, ta có', hot('E', 'Tung một đồng xu cân đối cho tới khi ra mặt ngửa. Gọi <i>N</i> là số lần tung. Xét kết quả lần tung đầu tiên, ta có'))
pp = pp.replace(f'E[<i>N</i>] = 1 + {TERM}', hot('E', f'E[<i>N</i>] = 1 + <span style="{P("markE")}">{HALF} · E[<i>N</i>]</span>,'))
pp = wrap(wrap(pp, '<p><strong>Ví dụ 4.7', '</div>', anchor('E')), '<p>Khi <i>y</i> thay', '</p>', anchor('R'))
p171 = ('<article class="z-paper" data-paper="original"><div class="run"><span>Chương 5. Bất đẳng thức</span><span>171</span></div><h2>5.2 Dự đoán bằng kỳ vọng có điều kiện</h2>'
        '<p>Giả sử ta muốn dự đoán <i>X</i> bằng một hàm <i>g</i>(<i>Y</i>) và đo sai số bằng <span style="white-space:nowrap">E[(<i>X</i> − <i>g</i>(<i>Y</i>))²]</span>.</p><p><strong>Định lý 5.3.</strong> <em>Nếu E[X²] &lt; ∞ thì sai số trên nhỏ nhất khi g(Y) = E[X | Y].</em></p></article>')
sheetw = lambda b: f'<div style="display:flex;justify-content:center;padding:12px 0 240px">{b}</div>'

# Hỏi bằng câu tự gõ
aq = f'<div style="display:flex;gap:4px;align-items:flex-start"><span class="sec" style="flex:1">{P("ask.q")}</span>' + on(ibtn('pencil-line', 'Sửa câu hỏi', sm=True, size=14), 'ask.edit').replace('class="z-ibtn sm', 'style="margin:-2px 0" class="z-ibtn sm') + '</div>'
stop = on(btn('Dừng'), 'ask.edit'); go171 = on(btn('Mở trang 171'), 'go171')
ga = GATEA.replace('<button class="z-btn  ">Mở trang 171', f'<button onClick="{P("go171")}" class="z-btn  ">Mở trang 171').replace('<button class="z-btn  ">Viết phỏng đoán', f'<button onClick="{P("ask.guess")}" class="z-btn  ">Viết phỏng đoán').replace('<button class="z-btn  ">Vẫn hỏi', f'<button onClick="{P("ask.still")}" class="z-btn  ">Vẫn hỏi').replace('<a href="#"', f'<a href="#" onClick="{P("ask.known")}"')
gform = col(sp('Phỏng đoán của bạn', 't-label sec')) + typ(f'<label class="z-field"><input aria-label="Phỏng đoán của bạn" placeholder="Viết một dòng"></label>', 'ask.gv', 'ask.setGuess', 'ask.guessKey', 'focusRef')
recent = f'<div style="display:flex;flex-direction:column"><span class="t-small ter" style="padding:2px 0 4px">Thử một câu</span><sc-for list="{P("ask.recent")}" as="r" hint-placeholder-count="4"><button class="z-row" style="margin:0 -8px;width:calc(100% + 16px);padding:0 8px" onClick="{P("r.go")}">{icon("messages-square",14,style="color:var(--text-tertiary)")}<span class="name ell">{P("r.q")}</span></button></sc-for></div>'
af = lambda k, body, acts='': iff('ask.' + k, fold(ai_card('Hỏi', body, acts), 'fold'))
form = typ(f'<label class="z-field"><input aria-label="Câu hỏi" placeholder="Hỏi về tài liệu trong project">{on(ibtn("arrow-up","Gửi câu hỏi (Enter)",sm=True,size=14), "ask.submit")}</label>', 'ask.dv', 'ask.setDraft', 'ask.key', 'focusRef')
also = rule + '<span class="sec">Trang 171 cũng nói về điều này, bạn chưa đọc.</span>' + f'<div style="display:flex;gap:8px">{go171}{on(btn("Viết phỏng đoán"), "ask.guess")}{on(btn("Vẫn hỏi"), "ask.still")}</div>'
askui = ''.join([af('isEdit', iff('ask.about', col(sp('Về đoạn đang chọn', 't-small ter'), quote(P('ask.about')), gap=2)) + form + recent), af('isFind', aq + wait('Đang tìm trong tài liệu…'), stop), af('isGate', aq + GATE, ga),
    af('isGuess', aq + gform, on(btn('Gửi', 'primary'), 'ask.sendGuess') + on(btn('Bỏ qua, vẫn hỏi', 'ghost'), 'ask.still')),
    af('isNone', aq + '<span>Không thấy trong tài liệu của project.</span><span class="sec">Còn 212 trang đang nhận dạng chữ, chưa tìm được trong đó.</span>', on(btn('Hỏi câu khác'), 'ask.edit')),
    ladder('D', aq), ladder('P', aq), ladder('B', aq, also)])

# Ghi chú
SA = {'R': {'a': quote(SRC0, pg(142)), 'b': quote(SRCY, pg(142)), 'off': QR}, 'E': {'a': quote('E[<i>N</i>] = 1 + …', pg(142)), 'b': quote(f'… {HALF} · E[<i>N</i>]', pg(142)), 'off': quote(f'… {HALF} · E[<i>N</i>]', pg(142))}}
WHYS = {'R': WHY, 'E': f'{HALF} trong câu gốc là xác suất ra sấp, không phải số lần tung.'}
MISSAT = {'R': {'a': f'Công thức ở đầu mục 4.3, nói đại lượng này tính cái gì. {pg(142)}', 'b': f'Câu bắt đầu bằng “Khi y thay đổi”. {pg(142)}'}, 'E': {'a': f'Số hạng đầu của phương trình. {pg(142)}', 'b': f'Số hạng sau của phương trình. {pg(142)}'}}
LINK = {'R': VS, 'E': 'Vì sao dùng lại được chính E[<i>N</i>] sau một lần ra sấp?'}
FULL = {'R': SRC1 + ', ' + SRC2, 'E': f'E[<i>N</i>] = 1 + {HALF} · E[<i>N</i>]'}
def fb(k):
    f = f'f{k}.'; S_ = SA[k]
    src = iff('r.sa', S_['a']) + iff('r.sb', S_['b']) + iff('r.off', S_['off']) + iff('r.none', '<span class="sec">Có thể vẫn đúng, chỉ là đoạn này không nói.</span>') + iff('r.unsure', quote(FULL[k], pg(142)))
    vds = ''.join(iff('r.' + n, verdict(n)) for n in ['match', 'off', 'none', 'unsure']) + iff('r.fresh', fresh)
    mine_ = P('r.pre') + f'<span style="{P("r.ul")}">{P("r.hit")}</span>' + P('r.post')
    why = iff('r.off', f'<span>{WHYS[k]}</span>' + iff(f + 'stay', f'<span>Đã đọc lại trang 142, ý này vẫn chưa khớp với câu gốc.</span>')) + iff('r.unsure', '<span>Mình chưa phân định được ý này. Bạn so hai câu trên nhé.</span>')
    rows = (f'<sc-for list="{P(f + "ideas")}" as="r" hint-placeholder-count="2"><div style="display:flex;flex-direction:column;gap:4px"><div style="display:flex;align-items:center;gap:8px">{vds}</div>'
            f'<div style="display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:2px 20px;align-items:start"><span>{mine_}</span><span>{src}</span></div>{why}</div></sc-for>')
    miss = iff(f + 'missAny', col(verdict('miss'), iff(f + 'missA', f'<span>{MISSAT[k]["a"]}</span>'), iff(f + 'missB', f'<span>{MISSAT[k]["b"]}</span>')))
    acts = iff(f + 'canFix', on(btn('Sửa và kiểm lại', '', 'pen-line'), f + 'fix')) + iff(f + 'dirty', on(REDO, f + 'run')) + iff(f + 'canArgue', on(btn('Tôi không đồng ý', 'ghost'), f + 'argue'))
    main = inline(said(P(f + 'line')) + heads() + rows + miss + iff(f + 'full', rule + linkq(LINK[k])), acts)
    cant = inline(said('Mình chưa đủ căn cứ để trả lời. Đây là câu gốc để bạn so.') + heads() + f'<div style="display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:20px"><span>{P(f + "checked")}</span><span>{quote(FULL[k], pg(142))}</span></div>', iff(f + 'canFix', on(btn('Sửa và kiểm lại', '', 'pen-line'), f + 'fix')) + iff(f + 'dirty', on(REDO, f + 'run')))
    cp = inline('<span>Câu này gần giống nguyên văn. Thử nói bằng lời của bạn.</span>')
    wt = inline(wait('Đang so với đoạn gốc…'), on(btn('Dừng'), f + 'clear'))
    return ''.join(iff(f + n, fold(b, f + 'clear')) for n, b in [('isWait', wt), ('isCopy', cp), ('isCant', cant), ('isMain', main)])
def writer(k): return (f'<textarea class="ai-w" rows="2" aria-label="Lời của bạn" placeholder="Viết lại bằng lời của bạn" value="{P(f"f{k}.v")}" onChange="{P(f"f{k}.set")}" onKeyDown="{P(f"f{k}.key")}" onFocus="{P(f"f{k}.focus")}" ref="{P(f"ref{k}")}"></textarea>' + fb(k))
nt = (f'<div class="z-note" style="padding-top:24px"><h1>Kỳ vọng có điều kiện</h1><blockquote>{FULLQ}{chip("Giáo trình Xác suất · 142")}</blockquote>{writer("R")}'
      + iff('q2', f'<blockquote style="margin-top:20px">Tung một đồng xu cân đối cho tới khi ra mặt ngửa. Gọi N là số lần tung. Xét kết quả lần tung đầu tiên, ta có E[N] = 1 + {HALF} · E[N]. {chip("Giáo trình Xác suất · 142")}</blockquote>{writer("E")}') + '</div>')
askbtn = ASKB.replace('style="', f'style="background:{P("askBg")};').replace('<button ', f'<button onClick="{P("toggleAsk")}" ')
st_ = pst().replace(ASKB, askbtn).replace(read_btn(), iff('seen', read_btn(), 'true') + iff('unseen', read_btn('Chưa đọc'))).replace('<span>142 / 420</span>', f'<span>{P("page")} / 420</span>')
back = iff('p171', f'<div style="position:absolute;right:20px;bottom:42px;z-index:4"><button onClick="{P("back")}" class="z-btn z-float" style="border-radius:14px">{icon("arrow-left",14)}Quay lại tr. 142<span class="ter" style="font-weight:400;font-size:11px">Alt ←</span></button></div>')
wl = f'<div ref="{P("wellRef")}" style="position:absolute;inset:0;overflow:auto;background:var(--bg-sunken)">' + iff('p142', sheetw(pp), 'true') + iff('p171', sheetw(p171)) + '</div>'
NCHK = iff('checkReady', f'<button onClick="{P("checkRun")}" class="z-btn ghost" style="height:22px;font:500 11px/16px var(--font-ui);color:var(--accent);padding:0 6px">{icon("message-square-check",14)}Kiểm tra ý hiểu<span class="ter" style="font-weight:400">Ctrl Enter</span></button>', 'true')   # cùng mẫu với note.py
proto = app(sidebar(GT, (GT, KV)), [pane(tab(GT, active=True), wl, st_, True, flex=55, overlay=pop(askui) + back), pane(tab(KV, 'note', True), f'<div style="position:absolute;inset:0;overflow:auto">{nt}</div>', note_status(P('words')).replace('<span>Đã lưu</span>', '<span>Đã lưu</span>' + NCHK), flex=45)]).replace('<div class="z-win">', f'<div class="z-win" tabindex="-1" ref="{P("rootRef")}" onKeyDown="{P("keys")}" style="height:100vh;outline:0">', 1)
JS = r'''const plain = s => s.normalize('NFD').replace(/[\u0300-\u036f]/g, '').replace(/đ/g, 'd').replace(/Đ/g, 'D').toLowerCase();
const SRC = { R: 'ky vong co dieu kien e x y la mot bien ngau nhien nhan gia tri e x y y khi y y', E: 'tung mot dong xu can doi cho toi khi ra mat ngua goi n la so lan tung xet ket qua lan tung dau tien ta co' };
// Luật từ khóa thay cho model, chỉ để bấm thử.
const IDEA = { R: { off: /(một )?con số( cố định)?|cố định|hằng số/i, a: /trung binh|ky vong cua/, b: /thay doi|tuy|phu thuoc|ngau nhien|theo y|khac/ }, E: { off: /(1\/2|½|nửa) (lần|lượt)/i, a: /mat|ton|1 luot|mot luot|them 1|them mot|cong 1|\+ ?1|1 \+/, b: /lai|giong|tu dau|nhu cu|ban dau/ } };
const NONE = /nho nhat|lon nhat|khong am|phuong sai|nam giua/;
const TRY = { E: { on: /giong|nhu cu|ban dau|tu dau|lap lai|nhu luc|e\[?n/, off: /1\/2|½|nua/ }, R: { on: /chua|khong|tuy|thay doi|4|3/, off: /roi|duoc|bang/ }, D: { on: /tuy|hoac|khong|chua|3/, off: /4/ }, P: { on: /trung binh|sai so|binh phuong|g\(|e\[/, off: /./ }, B: { on: /4|bon|2, ?4/, off: /3/ } };
const ABOUT = { R: 'kỳ vọng có điều kiện E[X | Y] là một biến ngẫu nhiên…', T: 'biến ngẫu nhiên', E: 'Tung một đồng xu cân đối cho tới khi ra mặt ngửa…' };
const RECENT = [['E[X | Y = y] và E[X | Y] khác nhau thế nào?'], ['Kỳ vọng có điều kiện dùng để dự đoán thế nào?'], ['Kỳ vọng có điều kiện cho biết điều gì?'], ['Martingale là gì?']];
class Component extends DCLogic {
  state = { sel: 'E', open: null, cards: {}, hl: { R: true }, q2: false, page: 142, cur: 'R', ask: { phase: 'edit', draft: '', q: '', guess: '', unread: true },
    note: { R: { v: 'Khi biết Y thì lấy trung bình của X. E[X | Y] là một con số cố định.', r: null }, E: { v: '', r: null } } };
  t = {}; el = {};
  later(k, ms, f) { clearTimeout(this.t[k]); this.t[k] = setTimeout(f, ms); }
  keys = e => {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'j') { e.preventDefault(); this.toggleAsk(); }
    else if (e.altKey && e.key === 'ArrowLeft' && this.state.page === 171) { e.preventDefault(); this.setState({ page: 142 }); }
    else if (e.key === 'Escape') {
      const c = this.state.cards[this.state.open === 'ask' ? this.state.ask.phase : this.state.open];
      if (c && c.menu) this.card(this.state.open === 'ask' ? this.state.ask.phase : this.state.open, { menu: false });
      else if (this.state.open) this.setState({ open: null }); else this.setState({ sel: null });
      this.root && this.root.focus({ preventScroll: true }); }
  };
  componentWillUnmount() { Object.values(this.t).forEach(clearTimeout); }
  toggleAsk() { const s = this.state, close = s.open === 'ask', about = ABOUT[s.sel] || ''; this.setState({ open: close ? null : 'ask', sel: null, ask: close ? s.ask : { ...s.ask, about, ...(about ? { phase: 'edit', draft: '' } : {}) } }); }
  show() { setTimeout(() => { const w = this.well, c = w && w.querySelector('.z-ai'); if (c) { const d = c.getBoundingClientRect().bottom + 16 - w.getBoundingClientRect().bottom; if (d > 0) w.scrollBy({ top: d, behavior: 'smooth' }); } }, 30); }
  card(k, p) { this.show(); this.setState({ cards: { ...this.state.cards, [k]: { ...(this.state.cards[k] || {}), ...p } } }); }
  start(kind) {
    const k = this.state.sel === 'T' ? 'R' : this.state.sel, old = this.state.cards[k];
    if (old && old.kind === kind) { this.setState({ open: k, sel: null }); return; }
    this.setState({ sel: null, open: k, cards: { ...this.state.cards, [k]: { kind, lvl: 'load', val: '' } } });
    this.later(k, 700, () => this.card(k, { lvl: 'l1' }));
  }
  send(k, text) {
    const c = this.state.cards[k] || {}, v = (text === undefined ? c.val || '' : text).trim(); if (!v) return;
    const s = plain(v), on = TRY[k].on.test(s), mode = on ? 'on' : TRY[k].off.test(s) ? 'off' : 'other';
    if (c.lvl === 'l2') this.card(k, { lvl: on ? 'done' : 'miss', last: v, val: '', menu: false });
    else this.card(k, { kind: 'un', lvl: 'l2', mode, last: v, val: '', menu: false });
  }
  toNote(which) { const k = which || (this.state.sel === 'E' ? 'E' : 'R'); this.setState({ sel: null, open: null, q2: this.state.q2 || k === 'E' }); setTimeout(() => { const e = this.el[k]; if (e) { e.focus(); e.setSelectionRange(e.value.length, e.value.length); e.scrollIntoView({ block: 'nearest' }); } }, 30); }
  note(k, p) { this.setState({ note: { ...this.state.note, [k]: { ...this.state.note[k], ...p } } }); }
  judge(k, v, old) {
    const I = IDEA[k], parts = []; let pos = 0;
    for (const raw of v.split(/([.;,\n]+(?=\s|$))/)) { const t = raw.trim(); if (/[^.;,\s]/.test(t)) { if (t.split(/\s+/).length < 3 && parts.length) parts[parts.length - 1] += ', ' + t; else parts.push(t); } }
    return parts.slice(0, 5).map(t => {
      const was = old && old.find(x => x.t === t); if (was) return { ...was, fresh: false };
      const s = plain(t), m = !/ngau nhien|khong phai/.test(s) && I.off.exec(t), a = I.a.test(s), b = I.b.test(s);
      return { t, k: m ? 'off' : NONE.test(s) ? 'none' : a || b ? 'match' : 'unsure', a: a && !m, b: b && !m, hit: m ? [m.index, m[0].length] : null, fresh: !!old };
    });
  }
  run(k) {
    const n = this.state.note[k], v = n.v.trim(); if (!v) return;
    const s = plain(v), w = s.replace(/[^a-z0-9]+/g, ' ').trim().split(' '), src = SRC[k];
    let hit = 0; for (let i = 0; i + 2 < w.length; i++) if (src.includes(w.slice(i, i + 3).join(' '))) hit++;
    if (w.length > 5 && hit / (w.length - 2) > .7) { this.note(k, { r: { kind: 'copy' } }); return; }
    const old = n.r && n.r.kind === 'main' ? n.r.ideas : null; this.note(k, { r: { kind: 'wait' } });
    this.later('n' + k, 1100, () => { const ideas = this.judge(k, v, old), known = ideas.some(x => x.k !== 'unsure'); this.note(k, { r: { kind: known ? 'main' : 'cant', ideas, v, stay: false, a: ideas.some(x => x.a), b: ideas.some(x => x.b) } }); });
  }
  line(r) {
    const c = q => r.ideas.filter(x => x.k === q).length, miss = (r.a ? 0 : 1) + (r.b ? 0 : 1);
    if (c('off')) return 'Có ' + c('off') + ' chỗ chưa khớp với tài liệu.';
    if (c('unsure')) return 'Mình chắc ' + (r.ideas.length - c('unsure')) + ' ý, còn ' + c('unsure') + ' ý chưa chắc.';
    if (c('none') === r.ideas.length) return 'Đoạn này không nói về các ý của bạn.';
    if (c('none')) return 'Phần tài liệu có nói thì khớp. ' + c('none') + ' ý không có trong đoạn này.';
    return miss ? 'Phần bạn nói khớp với tài liệu. Còn thiếu ' + miss + ' ý.' : 'Đúng với đoạn này.';
  }
  fix(k) { const n = this.state.note[k], bad = n.r.ideas && n.r.ideas.find(x => x.k === 'off'), e = this.el[k]; if (!e) return; this.note(k, { r: { ...n.r, fixing: true } }); e.focus(); const at = bad ? n.v.indexOf(bad.t) : -1; if (at >= 0) e.setSelectionRange(at + bad.hit[0], at + bad.hit[0] + bad.hit[1]); else e.setSelectionRange(n.v.length, n.v.length); }
  ask(p) { this.setState({ ask: { ...this.state.ask, ...p } }); }
  open1(k) { this.setState({ ask: { ...this.state.ask, phase: k }, cards: { ...this.state.cards, [k]: { kind: 'un', lvl: 'l1', val: '' } } }); }
  submit(q) {
    if (!q.trim()) return; this.ask({ q, draft: q, phase: 'find', guess: '', unread: true });
    const s = plain(q), to = /du doan|sai so/.test(s) ? 'gate' : /khac/.test(s) ? 'D' : /ky vong|ngau nhien|dong xu|xuc xac/.test(s) ? 'B' : 'none';
    this.later('ask', 900, () => to.length === 1 ? this.open1(to) : this.ask({ phase: to }));
  }
  renderVals() {
    const s = this.state, A = s.ask, out = {};
    for (const k of ['R', 'E', 'D', 'P', 'B']) {
      const c = s.cards[k] || {}, typed = k !== 'R' && k !== 'E', up = !!c.kind && (typed ? s.open === 'ask' && A.phase === k : s.open === k), un = up && c.kind === 'un', L = c.lvl;
      out['c' + k] = { open: up, brace: up || !!(s.note[k] && s.note[k].r), dotU: !!c.kind && !up && c.kind === 'un', dotD: !!c.kind && !up && c.kind === 'de', bar: s.sel === k || (k === 'R' && s.sel === 'T'),
        load: up && L === 'load', def: up && c.kind === 'de' && L !== 'load', l1: un && L === 'l1', l2: un && L === 'l2', l3: un && L === 'l3', done: un && L === 'done', miss: un && L === 'miss',
        tried: !!c.last, none: c.mode === 'none', on: c.mode === 'on', off: c.mode === 'off', other: c.mode === 'other', last: c.last || '', val: c.val || '', sendCls: 'z-btn ' + ((c.val || '').trim() ? 'primary' : ''),
        set: e => this.card(k, { val: e.target.value }), key: e => { if (e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing) { e.preventDefault(); this.send(k); } }, send: () => this.send(k),
        more: () => this.card(k, { menu: !c.menu }), menu: !!c.menu, more2: () => this.card(k, { lvl: 'l2', mode: 'none', last: '', menu: false }), explain: () => this.card(k, { lvl: 'l3', menu: false }), retry: () => this.card(k, { lvl: 'l2', mode: 'none', last: '' }),
        flag: () => this.card(k, { stuck: !c.stuck, menu: false }), flagT: c.stuck ? 'Bỏ đánh dấu còn vướng' : 'Đánh dấu còn vướng', copy: () => this.card(k, { menu: false }), rewrite: () => this.toNote(k === 'E' ? 'E' : 'R'), reopen: () => this.setState({ open: k, sel: null }) };
    }
    for (const k of ['R', 'E']) {
      const n = s.note[k], r = n.r || {}, main = r.kind === 'main', dirty = (main || r.kind === 'cant') && (!!r.fixing || n.v.trim() !== r.v), ideas = main ? r.ideas : [], line = main ? this.line(r) : '', full = line === 'Đúng với đoạn này.';
      out['f' + k] = { v: n.v, line, full, dirty, checked: r.v || '', canFix: !dirty && !full, set: e => this.note(k, { v: e.target.value, r: n.r && n.r.kind === 'copy' ? null : n.r }), key: e => { if ((e.ctrlKey || e.metaKey) && e.key === 'Enter') { e.preventDefault(); this.run(k); } },
        run: () => this.run(k), fix: () => this.fix(k), focus: () => { if (this.state.cur !== k) this.setState({ cur: k }); }, clear: () => { clearTimeout(this.t['n' + k]); this.note(k, { r: null }); }, ready: !n.r && !!n.v.trim(),
        isWait: r.kind === 'wait', isCopy: r.kind === 'copy', isCant: r.kind === 'cant', isMain: main, missAny: main && !(r.a && r.b), missA: !r.a, missB: !r.b, stay: !!r.stay, canArgue: !dirty && !r.stay && ideas.some(x => x.k === 'off'), argue: () => this.note(k, { r: { ...r, stay: true } }),
        ideas: ideas.map(x => { const h = x.hit || [0, 0]; return { pre: x.t.slice(0, h[0]), hit: x.t.slice(h[0], h[0] + h[1]), post: x.t.slice(h[0] + h[1]), ul: x.hit ? 'text-decoration:underline 2px var(--warning);text-underline-offset:5px' : '', match: x.k === 'match', off: x.k === 'off', none: x.k === 'none', unsure: x.k === 'unsure', sa: x.k === 'match' && x.a, sb: x.k === 'match' && x.b && !x.a, fresh: x.fresh }; }) };
      out['ref' + k] = (this['_r' + k] ||= el => { this.el[k] = el; });
    }
    const cls = k => (s.sel === k ? 'sel' : s.hl[k] ? 'hl' : ''), pick = k => e => { e.stopPropagation(); this.setState({ sel: k, open: null }); }, enter = k => e => { if (e.key === 'Enter') pick(k)(e); }, phase = {};
    for (const [n, p] of [['isEdit', 'edit'], ['isFind', 'find'], ['isGate', 'gate'], ['isGuess', 'guess'], ['isNone', 'none']]) phase[n] = s.open === 'ask' && A.phase === p;
    const still = () => { this.ask({ phase: 'find' }); this.later('ask', 900, () => this.open1('P')); }, sendGuess = () => { if (!A.guess.trim()) return; this.ask({ phase: 'find' }); this.later('ask', 900, () => { this.open1('P'); setTimeout(() => this.send('P', A.guess), 0); }); };
    const wc = (s.note.R.v + ' ' + s.note.E.v).trim().split(/\s+/).length + 24, e1 = s.cards.E;
    return { ...out, checkReady: out['f' + s.cur].ready, checkRun: () => this.run(s.cur), clsR: cls('R'), clsT: cls('T'), clsE: cls('E'), pickR: pick('R'), pickT: pick('T'), pickE: pick('E'), keyR: enter('R'), keyT: enter('T'), keyE: enter('E'), keys: this.keys, rootRef: (this._k ||= el => { this.root = el; }), q2: s.q2, page: s.page, p142: s.page === 142, p171: s.page === 171, words: String(wc),
      markE: s.open === 'E' && e1 && e1.kind === 'un' && e1.lvl !== 'load' ? 'background:var(--accent-soft);box-shadow:0 2px 0 var(--accent);padding:4px 3px' : '',
      hl: () => this.setState({ hl: { ...s.hl, [s.sel]: !s.hl[s.sel] }, sel: null }), copy: () => this.setState({ sel: null }), quote: () => this.toNote(), check: () => this.toNote(), define: () => this.start('de'), unstick: () => this.start('un'), fold: () => { this.setState({ open: null }); this.root && this.root.focus({ preventScroll: true }); },
      toggleAsk: () => this.toggleAsk(), seen: s.page === 142 || !A.unread, unseen: s.page !== 142 && A.unread, askBg: s.open === 'ask' ? 'var(--accent-soft)' : 'transparent', go171: () => { this.setState({ page: 171, open: null, sel: null }); if (this.well) this.well.scrollTop = 0; this.root && this.root.focus({ preventScroll: true }); }, back: () => { this.setState({ page: 142 }); this.root && this.root.focus({ preventScroll: true }); },
      wellRef: (this._w ||= el => { this.well = el; }), focusRef: (this._f ||= el => { if (el) setTimeout(() => el.focus({ preventScroll: true }), 0); }),
      ask: { ...phase, about: A.about || '', q: A.q, dv: A.draft, gv: A.guess, setDraft: e => this.ask({ draft: e.target.value }), key: e => { if (e.key === 'Enter' && !e.nativeEvent.isComposing) this.submit(A.draft); }, submit: () => this.submit(A.draft),
        edit: () => { clearTimeout(this.t.ask); this.ask({ phase: 'edit' }); }, guess: () => this.ask({ phase: 'guess' }), setGuess: e => this.ask({ guess: e.target.value }), guessKey: e => { if (e.key === 'Enter' && !e.nativeEvent.isComposing) sendGuess(); }, sendGuess, still, known: e => { e.preventDefault(); this.ask({ unread: false }); setTimeout(still, 0); },
        recent: RECENT.map(([q]) => ({ q, go: () => this.submit(q) })) } };
  }
}'''
write('ai/Prototype', 'Bấm thử: chọn chữ trên trang, viết trong ghi chú, hoặc nhấn Hỏi (phản hồi là mẫu)', 1440, 900, proto, script=JS, fluid=True,
      helmet='.ai-w{display:block;width:100%;min-height:52px;margin:0 0 12px;padding:0;border:0;outline:0!important;background:none;resize:none;field-sizing:content;font:400 16px/26px var(--font-ui)!important;caret-color:var(--accent)}')
