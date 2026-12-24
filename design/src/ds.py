import sys, os; sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from zb import *
css = open(PROJECT + '/shared/zbook.css', encoding='utf-8').read()
def toks(sel): return dict(re.findall(r'--([\w-]+):([^;]+);', re.search(re.escape(sel) + r'\{(.*?)\n\}', css, re.S).group(1)))
L = toks('.z'); D = {**L, **toks('.z[data-theme="dark"]')}
pd = re.search(r'data-paper="dark"\]\{(.*?)\}', css).group(1); PD = dict(x.split(':') for x in pd.replace('--','').split(';'))
def lum(h):
    c = [int(h[i:i+2], 16)/255 for i in (1, 3, 5)]; c = [x/12.92 if x <= .03928 else ((x+.055)/1.055)**2.4 for x in c]
    return .2126*c[0] + .7152*c[1] + .0722*c[2]
def cr(a, b): a, b = sorted((lum(a), lum(b)), reverse=True); return (a+.05)/(b+.05)
def head(t, s=''): return f'<div style="display:flex;flex-direction:column;gap:4px"><h1 style="margin:0;font:600 26px/34px var(--font-ui);letter-spacing:-.01em">{t}</h1>{f"<p class={chr(34)}sec{chr(34)} style={chr(34)}margin:0;max-width:720px;font-size:14px;line-height:22px{chr(34)}>{s}</p>" if s else ""}</div>'
def h2(t): return f'<h2 class="t-title" style="margin:0">{t}</h2>'

# --- Màu
def cell(v, under):
    return f'<td><div style="display:flex;align-items:center;gap:8px"><span style="flex:none;width:28px;height:20px;border-radius:4px;background:linear-gradient({v},{v}),{under};box-shadow:0 0 0 1px #00000024"></span><span class="num" style="font:400 12px/16px var(--font-code)">{v}</span></div></td>'
def table(rows):
    t = '<table class="z-spec"><thead><tr><th scope="col" style="width:27%">Token</th><th scope="col" style="width:20%">Sáng</th><th scope="col" style="width:20%">Tối</th><th scope="col" style="width:33%">Dùng cho</th></tr></thead><tbody>'
    return t + ''.join(f'<tr><th scope="row">{k}</th>{cell(L[k], L['bg-surface'])}{cell(PD[k] if k in PD else D[k], D['bg-surface'])}<td class="sec">{u}</td></tr>' for k, u in rows) + '</tbody></table>'
G = [('Nền', [('bg-chrome','Sidebar, dải tab, thanh dưới'),('bg-surface','Ghi chú, tab đang mở'),('bg-sunken','Nền quanh trang PDF, ô tìm'),('bg-raised','Thẻ, menu, bảng lệnh'),('bg-hover','Hover'),('bg-selected','Hàng đang chọn')]),
     ('Chữ và viền', [('text-primary','Nội dung'),('text-secondary','Nhãn, tab không mở'),('text-tertiary','Số trang, phần trăm'),('border-subtle','Chia vùng, chỉ trang trí'),('border-control','Viền ô nhập, checkbox')]),
     ('Nhấn', [('accent','Focus, link, nút chính, vùng thả'),('accent-on','Chữ trên nền nhấn'),('accent-soft','Nền vùng thả'),('read','Tiến độ đọc')]),
     ('Loại file', [('kind-pdf','Icon PDF, chip nguồn'),('kind-note','Icon ghi chú')]),
     ('Trạng thái', [('success','Khớp, đã xong'),('warning','Chưa khớp, OCR mờ'),('danger','Lỗi, xóa')]),
     ('Đánh dấu trên trang PDF (cột Tối là trang tối)', [('hl-yellow','Highlight vàng'),('hl-green','Highlight xanh lá'),('hl-blue','Highlight xanh dương'),('hl-pink','Highlight hồng'),('match','Chỗ khớp khi tìm'),('match-current','Chỗ khớp hiện tại')])]
def sec(g): return f'<section style="display:flex;flex-direction:column;gap:4px">{h2(g[0])}{table(g[1])}</section>'
col = lambda gs: '<div style="flex:1 1 0;min-width:0;display:flex;flex-direction:column;gap:28px">' + ''.join(map(sec, gs)) + '</div>'
write('Main', 'Màu', 1440, 890, f'<div style="padding:48px;display:flex;flex-direction:column;gap:32px">{head("Màu", "Khung lùi lại, tài liệu là vùng sáng nhất. Một màu nhấn chàm. Gạch là tài liệu nguồn, xanh mòng két là ghi chú, vàng là đánh dấu. AI không có màu riêng. Màu luôn đi cùng icon hoặc chữ.")}<div style="display:flex;gap:56px">{col([G[0],G[1],G[4]])}{col([G[2],G[3],G[5]])}</div></div>')

# --- Chữ, khoảng cách, bo góc, bóng, icon
T = [('Tiêu đề ghi chú','600 26px/34px var(--font-ui)','Kỳ vọng có điều kiện','Inter 26/34, 600'),('Ghi chú H2','600 20px/28px var(--font-ui)','Định lý kỳ vọng toàn phần','Inter 20/28, 600'),('Ghi chú H3','600 17px/26px var(--font-ui)','Trường hợp rời rạc','Inter 17/26, 600'),
     ('Ghi chú thân','400 16px/26px var(--font-ui)','Biết thêm Y thì mình đoán X sát hơn, nhưng Y vẫn ngẫu nhiên.','Inter 16/26, 400. Tùy chọn Source Serif 4'),('Tiêu đề hộp thoại','600 15px/22px var(--font-ui)','Gỡ PDF khỏi project?','Inter 15/22, 600'),('UI thân','400 13px/20px var(--font-ui)','Giáo trình Xác suất','Inter 13/20, 400. Đang chọn: 500'),
     ('Tab, nhãn','400 12px/16px var(--font-ui)','Bài tập có lời giải','Inter 12/16, 400. Đang mở: 500'),('Phụ','400 11px/16px var(--font-ui)','142 / 420','Inter 11/16, số cùng bề rộng'),('Code','400 14px/22px var(--font-code)','E[X] = E[E[X | Y]]','JetBrains Mono 14/22')]
tt = '<table class="z-spec"><thead><tr><th scope="col" style="width:20%">Vai trò</th><th scope="col" style="width:48%">Mẫu</th><th scope="col" style="width:32%">Font, cỡ/dòng, độ đậm</th></tr></thead><tbody>' + ''.join(f'<tr><td>{a}</td><td><span style="font:{f}" class="num">{x}</span></td><td class="sec">{d}</td></tr>' for a, f, x, d in T) + '</tbody></table>'
sp = '<div style="display:flex;align-items:flex-end;gap:20px">' + ''.join(f'<div style="display:flex;flex-direction:column;align-items:center;gap:6px"><span style="width:{n}px;height:{n}px;background:var(--accent);border-radius:1px"></span><span class="t-small sec num">{n}</span></div>' for n in [2,4,6,8,12,16,20,24,32]) + '</div>'
rd = '<div style="display:flex;gap:16px">' + ''.join(f'<div style="display:flex;flex-direction:column;gap:6px"><span style="width:88px;height:56px;border-radius:{r}px;background:var(--bg-sunken);box-shadow:inset 0 0 0 1px var(--border-control)"></span><span class="t-small sec">{r} · {n}</span></div>' for r, n in [(4,'hàng, chip'),(6,'nút, ô nhập'),(8,'thẻ, menu'),(12,'hộp thoại')]) + '</div>'
IC = [('file-text','PDF'),('notebook-pen','Ghi chú'),('library','Project'),('search','Tìm'),('panel-left','Sidebar'),('columns-2','Chia pane'),('list','Mục lục'),('quote','Trích'),('highlighter','Highlight'),('book-a','Giải nghĩa'),('messages-square','Hỏi'),('message-square-check','Kiểm tra ý hiểu'),('ellipsis','Thêm'),('scan-text','OCR'),('triangle-alert','Cảnh báo'),('settings','Cài đặt')]
ics = '<div style="display:grid;grid-template-columns:repeat(4,minmax(0,1fr));gap:14px 12px">' + ''.join(f'<div style="display:flex;align-items:center;gap:8px"><span class="{"k-pdf" if i=="file-text" else "k-note" if i=="notebook-pen" else ""}">{icon(i)}</span><span class="t-label">{n}</span></div>' for i, n in IC) + '</div>'
H = [('Thanh tiêu đề',36),('Dải tab',34),('Ô nhập',32),('Hàng sidebar, nút',28),('Thanh dưới',26),('Vùng bấm nhỏ nhất',24)]
hs = '<table class="z-spec"><thead><tr><th scope="col" style="width:70%">Chiều cao</th><th scope="col" style="width:30%">px</th></tr></thead><tbody>' + ''.join(f'<tr><td>{a}</td><td class="num">{b}</td></tr>' for a, b in H) + '</tbody></table>'
sh = '<div style="display:flex;gap:16px"><div class="z-float" style="width:180px;height:72px;padding:12px" >Thẻ, menu</div><div class="z-float" style="width:180px;height:72px;padding:12px;box-shadow:0 0 0 1px var(--border-subtle),var(--shadow-drag)">Thẻ đang kéo</div></div>'
blk = lambda t, b: f'<section style="display:flex;flex-direction:column;gap:14px">{h2(t)}{b}</section>'
write('kit/Type', 'Chữ, khoảng cách, icon', 1440, 890, f'<div style="padding:48px;display:flex;flex-direction:column;gap:32px">{head("Chữ, khoảng cách, icon", "Ghi chú dùng chữ không chân để khác với phần lớn sách PDF: nhìn là biết đâu là lời mình.")}<div style="display:flex;gap:56px"><div style="flex:1.35 1 0;display:flex;flex-direction:column;gap:32px">{blk("Chữ", tt)}{blk("Khoảng cách", sp)}</div><div style="flex:1 1 0;display:flex;flex-direction:column;gap:32px">{blk("Icon: Lucide, cỡ 16, nét 1,5", ics)}{blk("Bo góc", rd)}{blk("Đổ bóng, chỉ cho lớp nổi", sh)}{blk("Chiều cao cố định", hs)}</div></div></div>')

# --- Motion (chạy được)
M = [('fast','80 ms','linear','Hover, nhấn','80ms linear'),('base','120 ms','cubic-bezier(0, 0, .2, 1)','Menu, thanh chọn chữ, vùng thả','120ms cubic-bezier(0,0,.2,1)'),('move','160 ms','cubic-bezier(.4, 0, .2, 1)','Tab dạt chỗ, gập nhóm, thẻ AI','160ms cubic-bezier(.4,0,.2,1)'),('layout','200 ms','cubic-bezier(.4, 0, .2, 1)','Mở và đóng pane, ẩn sidebar','200ms cubic-bezier(.4,0,.2,1)')]
mr = ''.join(f'<div style="display:grid;grid-template-columns:110px 90px 220px 260px 1fr;gap:16px;align-items:center;height:52px;border-bottom:1px solid var(--border-subtle)"><span style="font:500 13px/20px var(--font-code)">{n}</span><span class="num">{d}</span><span class="sec">{c}</span><span class="sec">{u}</span><span style="height:28px;border-radius:6px;background:var(--bg-sunken);padding:4px;display:block"><span style="display:block;width:20px;height:20px;border-radius:4px;background:var(--accent);transform:translateX({{{{ x }}}});transition:transform {t}"></span></span></div>' for n, d, c, u, t in M)
rules = [('Chuyển tab, đổi trang, kết quả tìm, gõ chữ','0 ms, hiện ngay'),('Thẻ đang kéo','Bám con trỏ 1:1, không lò xo'),('Đoạn nguồn sau khi nhảy','Sáng 700 ms, mờ dần 500 ms'),('Hệ điều hành bật giảm chuyển động','move và layout về 0, giữ đổi màu')]
rl = '<table class="z-spec"><thead><tr><th scope="col" style="width:55%">Tình huống</th><th scope="col" style="width:45%">Quy tắc</th></tr></thead><tbody>' + ''.join(f'<tr><td>{a}</td><td class="sec">{b}</td></tr>' for a, b in rules) + '</tbody></table>'
write('kit/Motion', 'Motion, bấm Chạy để xem', 1440, 590, f'<div style="padding:48px;display:flex;flex-direction:column;gap:28px"><div style="display:flex;justify-content:space-between;align-items:flex-end">{head("Motion", "Ngắn, ngắt được, không nảy. Animation chỉ cho biết thứ gì vừa đi đâu.")}<button class="z-btn primary" onClick="{{{{ run }}}}">{icon("play")}Chạy</button></div><div>{mr}</div><div style="max-width:760px">{rl}</div></div>',
      script="class Component extends DCLogic {\n  state = { on: false };\n  renderVals() { return { x: this.state.on ? '430px' : '0px', run: () => this.setState({ on: !this.state.on }) }; }\n}")

# --- Component
def grp(t, b, gap=10): return f'<section style="display:flex;flex-direction:column;gap:10px"><h2 class="t-label sec" style="margin:0;font-weight:500">{t}</h2><div style="display:flex;flex-direction:column;gap:{gap}px;align-items:flex-start">{b}</div></section>'
def hz(*x, gap=8, wrap=True): return f'<div style="display:flex;gap:{gap}px;align-items:center;{"flex-wrap:wrap" if wrap else ""}">{"".join(x)}</div>'
def full(b, st=''): return f'<div style="width:100%;{st}">{b}</div>'
def lab(b, t): return f'<div style="display:flex;align-items:center;gap:12px;width:100%"><div style="width:240px">{b}</div><span class="t-small ter">{t}</span></div>'
def comp():
    c1 = (grp('Nút', hz(btn('Tạo project','primary'),btn('Chọn file','',"folder-open"),btn('Để sau','ghost'),btn('Xóa khỏi máy','danger')) + hz(btn('Hover','primary',state='is-hover'),btn('Nhấn','primary',state='is-pressed'),btn('Focus','primary',state='is-focus'),btn('Tắt','primary',disabled=True))
              + hz(ibtn('list','Mục lục'),ibtn('list','Mục lục, hover','is-hover'),ibtn('list','Mục lục, đang bật','is-on'),ibtn('list','Mục lục, tắt',disabled=True),kbd('Ctrl','Shift','F'),f'<span class="z-tip">Chia hai pane <span class="k">Ctrl \\</span></span>'))
          + grp('Ô nhập', full(field('', 'Tìm trong project')) + full(field('kỳ vọng', 'Tìm', state='is-focus', right=ibtn('x','Xóa chữ',sm=True,size=14))) + full(field('123', 'Mật khẩu', ic='lock', state='is-error')) + '<span class="t-label" style="color:var(--danger)">Mật khẩu chưa đúng, thử lại</span>' + hz(seg(['Tất cả','PDF','Ghi chú']), check(True), check(), switch(True,'Bật'), switch(False,'Tắt'), gap=14))
          + grp('Hàng sidebar', full(''.join([lab(row('Giáo trình Xác suất','pdf','40%'),'Thường'),lab(row('Giáo trình Xác suất','pdf',state='is-hover',more=True),'Hover'),lab(row('Giáo trình Xác suất','pdf','40%','is-selected'),'Đang chọn'),
              lab(row('Đề thi các năm','pdf',f'<span style="display:inline-flex;align-items:center;gap:5px">{ring(38)}128/340</span>'),'Đang OCR'),lab(row('Thống kê nhập môn','pdf','<span style="color:var(--accent);font-weight:500">Tìm lại</span>','is-missing'),'Mất file'),lab(row('Luật số lớn','note'),'Ghi chú'),lab(row('Luật số lớn','note','','is-dragging'),'Đang kéo')]), 'display:flex;flex-direction:column;gap:2px'))
          + grp('Tab', full(f'<div class="z-pane is-focused"><div class="z-tabs">{tab("Giáo trình", active=True)}{tab("Bài tập", preview=True)}</div></div>') + full(f'<div class="z-pane"><div class="z-tabs">{tab("Luật số lớn","note",True)}{tab("Giáo trình")}</div></div>') + '<span class="t-small ter">Trên: pane đang focus, tab nghiêng là xem trước. Dưới: pane không focus.</span>'))
    menu = ('<div class="z-float z-menu" role="menu" style="width:260px">' + ''.join(f'<button class="item {"is-on" if i==0 else ""}" role="menuitem">{icon(ic)}{t}<span class="meta">{k}</span></button>' for i, (ic, t, k) in enumerate([('columns-2','Mở bên cạnh','Alt bấm'),('book-open-check','Đánh dấu đã đọc',''),('pencil-line','Đổi tên','F2')])) + f'<hr><button class="item" role="menuitem">{icon("x")}Gỡ khỏi project<span class="meta">Del</span></button></div>')
    c2 = (grp('Thanh khi chọn chữ: đủ chỗ, pane hẹp, và khi nhấn vào highlight', selbar() + hz(selbar(compact=True), hlbar())) + grp('Menu', menu)
          + grp('Chip nguồn và nhãn', hz(chip('Giáo trình · 142'),chip('Luật số lớn','note'),chip('Đề thi · 12',broken=True)) + hz(tag('Chưa đọc'),ocr_low(),tag('Chưa nhận dạng được','warn','triangle-alert'),tag('Đã xong','ok','check')))
          + grp('Tiến độ', full(progress(40)) + full(progress(100)) + hz(ring(12),ring(38),ring(80),'<span class="t-small ter">Việc nền</span>')))
    c3 = (grp('Thông báo', toast('Đã trích vào Kỳ vọng có điều kiện','Mở') + full(banner('Còn 212 trang đang nhận dạng, kết quả có thể thiếu', tone='info', ic='scan-text')) + full(banner('Bản scan mờ, chữ nhận dạng có thể sai')) + full(banner('Chưa lưu được ghi chú', 'Lưu nơi khác', 'danger')))
          + grp('Kéo thả', f'<div style="position:relative;height:40px;width:220px">{ghost("Giáo trình Xác suất")}{pointer(170,22)}</div>' + full(f'<div style="position:relative;height:72px">{drop("Mở bên phải")}</div>') + full(f'<div class="z-dropzone">{icon("upload",20)}<span>Thả PDF vào đây hoặc <a href="#">chọn file</a></span></div>')))
    dlg = f'<div class="z-float z-dialog" role="dialog" aria-label="Gỡ project" style="width:100%"><span class="t-title">Gỡ “Giải tích 1” khỏi Zbook?</span><span class="sec">Thư mục ghi chú và các PDF vẫn nằm trên máy. Tiến độ và highlight được giữ lại, bạn có thể mở lại thư mục này bất cứ lúc nào.</span><div class="acts">{btn("Giữ lại")}{btn("Gỡ khỏi Zbook","primary")}</div></div>'
    cs = 'flex:1 1 0;min-width:0;display:flex;flex-direction:column;gap:28px'
    return f'<div style="padding:40px;display:flex;gap:40px"><div style="{cs}">{c1}</div><div style="{cs};flex-grow:1.1">{c2}</div><div style="{cs}">{c3}{grp("Hộp thoại", dlg)}</div></div>'
def p_(k, t, c=''): return f'<div style="display:flex;flex-direction:column;gap:4px;align-items:flex-start">{verdict(k)}<span>{t}</span>{c}</div>'
def ai_states():
    src = chip('Giáo trình · 142')
    q = lambda t: f'<span class="sec">{t}</span>'
    rd = lambda t: f'<span style="font:400 14px/22px var(--font-read);color:var(--text-secondary)">“{t}”</span>'
    area = lambda ph: f'<textarea class="z-area" rows="2" aria-label="Câu trả lời của bạn" placeholder="{ph}"></textarea>'
    N = '<i class="v">N</i>'; half = f'{frac(1,2)} · E[{N}]'; more = ibtn('ellipsis', 'Thêm: Giải thích bước này'); sp_ = '<span style="flex:1"></span>'
    line = lambda t: f'<span style="font-weight:600">{t}</span>'
    a = (ai_card('Hỏi', rd(f'Xét kết quả lần tung đầu tiên, ta có E[{N}] = 1 + {half}') + f'<span>{src}</span><span>Số hạng {half} ứng với trường hợp nào của lần tung đầu?</span>' + area('Thử trả lời một câu'), btn('Gửi') + sp_ + more, right=steps(1))
         + ai_card('Hỏi', '<span>Đúng là lần tung đầu ra sấp. Bạn chưa nói đã mất bao nhiêu lượt. Lúc này bài toán khác gì lúc chưa tung?</span>' + area('Thử trả lời một câu'), btn('Gửi') + btn('Giải thích bước này','ghost'), right=steps(2))
         + ai_card('Hỏi', f'<span>Các lần tung độc lập, nên sau một lần sấp bạn đứng trước đúng bài toán ban đầu: còn trung bình E[{N}] lần tung nữa. Trường hợp này có xác suất {frac(1,2)}, nên đóng góp {half}.</span><span>{src}</span>', btn('Viết lại một câu','','pen-line') + sp_ + btn('Còn vướng','ghost','flag'), right=steps(3)))
    b = (ai_card('Kiểm tra ý hiểu', line('Có 1 chỗ chưa khớp với tài liệu.') + p_('match','“lấy trung bình của X khi đã biết Y”',src) + p_('off','“một con số cố định”. Đoạn gốc viết “là một biến ngẫu nhiên”: giá trị còn đổi theo Y.',src) + p_('miss','Điều gì xảy ra khi <i class="v">y</i> thay đổi.',src)
                 + '<div style="border-top:1px solid var(--border-subtle);padding-top:10px">Vì sao E[X | Y = 1] là một con số, còn E[X | Y] thì không?</div>', btn('Sửa và kiểm lại') + btn('Tôi không đồng ý','ghost'), ic='message-square-check')
         + ai_card('Kiểm tra ý hiểu', line('Mình chắc 1 ý, còn 1 ý chưa chắc.') + p_('match','“nó thay đổi theo Y”',src) + p_('none','“dùng để dự đoán X”. Có thể vẫn đúng, đoạn này không nói tới.') + p_('unsure','“nó là trung bình của các trung bình”. Bạn tự so với câu gốc nhé.',src), btn('Sửa và kiểm lại'), ic='message-square-check'))
    c = (ai_card('Giải nghĩa', f'<span><strong style="font-weight:600">Biến ngẫu nhiên:</strong> đại lượng có giá trị tùy theo kết quả phép thử. Ở đây E[X | Y] có giá trị tùy vào Y.</span><span>{src}</span>', ic='book-a')
         + ai_card('Hỏi', q('Kỳ vọng có điều kiện dùng để dự đoán thế nào?') + '<span>Bạn chưa đọc phần này. Đọc trước hoặc thử đoán sẽ dễ nhớ hơn.</span>', '<div style="display:flex;flex-direction:column;gap:8px;align-items:flex-start"><div style="display:flex;gap:8px">' + btn('Mở trang 171') + btn('Viết phỏng đoán') + btn('Vẫn hỏi') + '</div><a href="#" class="t-label">Tôi đã học phần này rồi</a></div>')
         + ai_card('Hỏi', f'<label class="z-field"><input aria-label="Câu hỏi" placeholder="Hỏi về phần bạn đã đọc"></label>')
         + ai_card('Hỏi', f'<div style="display:flex;align-items:center;gap:8px" class="sec">{icon("loader-circle",16,"z-spin")}<span>Đang tìm trong trang đã đọc…</span></div>', btn('Dừng')))
    cs = 'flex:1 1 0;display:flex;flex-direction:column;gap:20px;align-items:flex-start'
    return f'<div style="padding:40px;display:flex;gap:48px;width:fit-content"><div style="{cs}">{a}</div><div style="{cs}">{b}</div><div style="{cs}">{c}</div></div>'
write('kit/AiCards', 'Thẻ AI: Hỏi ba lượt, Kiểm tra ý hiểu, Giải nghĩa, sáng', 1256, 920, ai_states())
write('kit/AiCardsDark', 'Thẻ AI, tối', 1256, 920, ai_states(), theme='dark')
write('kit/Components', 'Component, sáng', 1440, 900, comp())
write('kit/ComponentsDark', 'Component, tối', 1440, 900, comp(), theme='dark')
layout('ds', [('Design system', ['Main', 'kit/Type']), ('Component và motion', ['kit/Components', 'kit/ComponentsDark']), ('Thẻ AI và motion', ['kit/AiCards', 'kit/AiCardsDark', 'kit/Motion'])])

bad = [(t, k, b, round(cr(d[k], d[b]), 2)) for t, d in (('sáng', L), ('tối', D)) for k in ['text-primary','text-secondary','text-tertiary','accent','kind-pdf','kind-note','success','warning','danger'] for b in ['bg-chrome','bg-surface','bg-sunken','bg-raised'] if cr(d[k], d[b]) < 4.5]
print('Cặp dưới 4,5:1:', bad or 'không có', '| chữ phụ trên nền chọn', round(cr(L['text-secondary'], L['bg-selected']),2), round(cr(D['text-secondary'], D['bg-selected']),2), '| nút chính', round(cr(L['accent'],L['accent-on']),2), round(cr(D['accent'],D['accent-on']),2))

# --- token cho code
norm = lambda d: {k: v.strip() for k, v in d.items() if v.strip().startswith('#')}
json.dump({'color': {'light': norm(L), 'dark': norm(D)},
  'paper': {'original': {'bg': L['paper'], 'text': L['paper-text']}, 'soft': {'bg': '#F6EEDD', 'text': '#3B3226'}, 'dark': {'bg': PD['paper'], 'text': PD['paper-text'], **{k: v for k, v in PD.items() if k[:2] == 'hl' or k == 'match'}}},
  'shadow': {t: {k: d['shadow-' + k] for k in ('float', 'drag')} for t, d in (('light', L), ('dark', D))},
  'font': {'ui': 'Inter', 'read': 'Source Serif 4', 'code': 'JetBrains Mono'},
  'type': {k: dict(zip(('size', 'line', 'weight'), v)) for k, v in {'note-h1': (26, 34, 600), 'note-h2': (20, 28, 600), 'note-h3': (17, 26, 600), 'note-body': (16, 26, 400), 'dialog-title': (15, 22, 600), 'ui': (13, 20, 400), 'label': (12, 16, 400), 'small': (11, 16, 400), 'code': (14, 22, 400)}.items()},
  'space': [2, 4, 6, 8, 12, 16, 20, 24, 32], 'radius': {'row': 4, 'control': 6, 'card': 8, 'dialog': 12},
  'size': {'titlebar': 36, 'tabs': 34, 'input': 32, 'row': 28, 'button': 28, 'statusbar': 26, 'hit-min': 24, 'sidebar': 256, 'sidebar-min': 200, 'sidebar-max': 400, 'pane-min': 360, 'divider': 1, 'divider-hit': 9, 'note-column': 680, 'ai-card': 360, 'window-min': [960, 600], 'icon': 16, 'icon-stroke': 1.5},
  'motion': {'fast': [80, 'linear'], 'base': [120, 'cubic-bezier(0,0,.2,1)'], 'move': [160, 'cubic-bezier(.4,0,.2,1)'], 'layout': [200, 'cubic-bezier(.4,0,.2,1)'], 'flash': {'hold': 700, 'fade': 500}}, 'drag-threshold': 4, 'edge-zone': 0.25},
  open(os.path.join(ROOT, 'tokens.json'), 'w', encoding='utf-8'), ensure_ascii=False, indent=2)
