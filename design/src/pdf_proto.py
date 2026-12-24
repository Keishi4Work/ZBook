# Chạy từ pdf.py. Bản chạy thử màn đọc: tab nhớ vị trí, bôi đen, highlight, trích, mục lục, zoom, màu trang, OCR.
def HP(s): return '{{ ' + s + ' }}'
def iff(k, b, d='false'): return f'<sc-if value="{HP(k)}" hint-placeholder-val="{HP(d)}">{b}</sc-if>'
def paper_plain(n, run, h, body): return f'<article class="z-paper" data-paper="original" style="zoom:1"><div class="run"><span>{run}</span><span>{n}</span></div><h2>{h}</h2>{body}</article>'
p160 = paper_plain(160, 'Chương 5. Bất đẳng thức', '5.1 Bất đẳng thức Markov', '<p><strong>Định lý 5.1.</strong> <em>Cho X là biến ngẫu nhiên không âm và a &gt; 0. Khi đó</em></p><div class="eq"><span>P(<i>X</i> ≥ <i>a</i>) ≤ ' + frac('E[<i>X</i>]', '<i>a</i>') + '.</span></div><p>Bất đẳng thức này chỉ cần biết kỳ vọng, nên áp dụng được rất rộng nhưng thường khá lỏng.</p><p><strong>Ví dụ 5.2.</strong> Nếu thời gian chờ trung bình là 10 phút thì xác suất chờ từ 40 phút trở lên không vượt quá ' + frac(1,4) + '.</p>')
p188 = paper_plain(188, 'Chương 6. Luật số lớn', '6.1 Luật yếu số lớn', '<p>Gieo một con xúc xắc nhiều lần, trung bình các lần gieo tiến dần về 3,5. Mục này phát biểu chính xác hiện tượng đó.</p><p><strong>Định lý 6.1.</strong> <em>Cho X₁, X₂, … độc lập, cùng phân phối, có kỳ vọng μ và phương sai hữu hạn. Khi đó với mọi ε &gt; 0, xác suất để trung bình mẫu lệch khỏi μ quá ε tiến về 0 khi số quan sát tăng.</em></p>')
def pg(html_, doc, n):  # một trang có lớp highlight nằm dưới chữ, tọa độ theo đơn vị trang nên không phụ thuộc zoom
    layer = (f'<sc-for list="{HP(f"hl{n}")}" as="r" hint-placeholder-count="0"><i style="{HP("r.css")}"></i></sc-for>'
             f'<sc-for list="{HP(f"mk{n}")}" as="r" hint-placeholder-count="0"><span style="{HP("r.css")}"><button class="z-ibtn sm" aria-label="Đã trích vào Kỳ vọng có điều kiện" title="Đã trích vào Kỳ vọng có điều kiện" style="color:var(--kind-note)">{icon("quote",14)}</button></span></sc-for>')
    html_ = re.sub(r'zoom:[\d.]+', f'zoom:{HP("zoom")};isolation:isolate', html_, count=1).replace('data-paper="original"', f'data-paper="{HP("paper_"+doc)}" data-page="{n}"')
    return html_.replace('</article>', layer + '</article>')
def docwell(doc, pages, sel_ok='text'):
    return (f'<div ref="{HP("ref_"+doc)}" onScroll="{HP("onScroll")}" onPointerUp="{HP("onUp")}" onPointerDown="{HP("onDown")}" style="position:absolute;inset:0;overflow:auto;background:var(--bg-sunken);visibility:{HP("vis_"+doc)}">'
            f'<div style="display:flex;flex-direction:column;align-items:safe center;gap:12px;padding:12px 0 120px">{pages}</div></div>')
gt = docwell('gt', pg(paper_expectation(hl=False, quoted=False), 'gt', 142) + pg(paper_next(), 'gt', 143) + pg(p160, 'gt', 160) + pg(p188, 'gt', 188))
bt_ = docwell('bt', pg(paper_exercise(), 'bt', 23))
sc_tag = f'<div style="position:absolute;top:14px;right:16px;{UI}">{iff("ocrRun", tag("Đang nhận dạng trang này", "", "scan-text"), "true")}{iff("ocrDone", tag("Đã nhận dạng", "ok", "check"))}</div>'
dt_ = docwell('dt', pg(paper_scan(extra=sc_tag).replace('filter:blur(0.25px);', '').replace('style="position:relative;padding:62px', f'style="user-select:{HP("scanSel")};position:relative;padding:62px'), 'dt', 129))
tabs2 = (f'<sc-for list="{HP("tabs")}" as="t" hint-placeholder-count="3"><button class="{HP("t.cls")}" onClick="{HP("t.pick")}" style="padding-right:14px">{kind_icon("pdf",14)}<span class="ell">{HP("t.name")}</span></button></sc-for>')
def orow(t, p, lv): 
    ok = p in (142, 143, 160, 188) and t[:2] != '4.' or t[:3] in ('4.3', '4.4')
    k = 'o' + str(p)
    return (f'<button class="{HP(k)}" onClick="{HP("go"+str(p))}" style="padding-left:{14 if lv==1 else 28}px"><span class="name ell">{t}</span><span class="meta">{p}</span></button>' if ok else
            f'<div class="z-row" style="padding-left:{14 if lv==1 else 28}px;pointer-events:none"><span class="name ell ter">{t}</span><span class="meta">{p}</span></div>')
outl = iff('outline', f'<aside aria-label="Mục lục" style="width:264px;flex:none;height:100%;background:var(--bg-surface);border-right:1px solid var(--border-subtle);overflow:auto"><div style="display:flex;align-items:center;height:36px;padding:0 6px 0 14px"><span class="t-label-on" style="flex:1">Mục lục</span><button class="z-ibtn sm" aria-label="Đóng mục lục" onClick="{HP("togOutline")}">{icon("x",14)}</button></div>'
     + iff('isGt', '<div style="padding:0 6px;display:flex;flex-direction:column;gap:1px">' + ''.join(orow(t, p, l) for l, t, p in OUT) + '</div>', 'true') + iff('notGt', '<p class="sec" style="margin:4px 14px">File này không có mục lục. Bạn có thể nhấn vào số trang để tới trang cần đọc.</p>') + '</aside>')
def ab(b, h): return b.replace('<button ', f'<button onClick="{HP(h)}" ', 1)
bar_ = iff('bar', f'<div class="z-float z-selbar" role="toolbar" aria-label="Thao tác với đoạn chọn" style="position:absolute;z-index:6;left:{HP("bx")}px;top:{HP("by")}px;white-space:nowrap"><button class="z-ibtn" aria-label="Highlight" title="Highlight" onClick="{HP("mark")}" style="position:relative">{icon("highlighter")}<i style="position:absolute;left:6px;right:6px;bottom:3px;height:3px;border-radius:2px;background:{HP("lastCol")}"></i></button>'
     + ab(btn('Trích','ghost','quote'),'quote') + ab(btn('Giải nghĩa','ghost','book-a'),'aiD') + ab(btn('Hỏi','ghost','messages-square'),'aiU') + ab(btn('Kiểm tra ý hiểu','ghost','message-square-check'),'aiK') + '<span class="sep"></span>' + ab(ibtn('copy','Copy'),'copy') + '</div>')
def aicard(key, title, ic, inner):   # khung thẻ thật, đặt theo quy tắc phải, dưới, dính đáy; nội dung AI mẫu nằm ở ai/Prototype
    return iff(key, f'<section class="z-float z-ai" aria-label="{title}" style="position:absolute;z-index:7;left:{HP("ax")}px;top:{HP("ay")};bottom:{HP("ab")};width:{HP("aw")}px"><div class="head">{icon(ic,16,style="color:var(--accent)")}<span style="flex:1">{title}</span>{ab(ibtn("minus","Thu gọn (Esc)",sm=True,size=14),"foldAi")}</div>'
               f'<div class="body">{inner}</div></section>')
said = f'<span style="font:400 14px/22px var(--font-read);color:var(--text-secondary)">“{HP("aiText")}”</span>'
smp = lambda t: f'<span class="sec">{t} Phản hồi mẫu bấm thử được ở tab AI học tập.</span>'
aiui = (aicard('aD', 'Giải nghĩa', 'book-a', said + smp('Nghĩa của đoạn này theo ngữ cảnh trang hiện ở đây.')) + aicard('aU', 'Hỏi', 'messages-square', said + '<span style="font-weight:500">Đoạn này nối với câu ngay trước nó thế nào?</span><textarea class="z-area" rows="2" aria-label="Câu trả lời của bạn" placeholder="Thử trả lời một câu"></textarea>' + smp('AI trích câu cần nhìn và hỏi một câu dẫn.'))
     + aicard('aJ', 'Hỏi', 'messages-square', '<span class="t-small ter">Về đoạn đang chọn</span>' + said + '<label class="z-field"><input aria-label="Câu hỏi" placeholder="Hỏi về tài liệu trong project"></label>' + smp('AI trích câu liên quan rồi hỏi lại một câu.'))
     + aicard('aK', 'Kiểm tra ý hiểu', 'message-square-check', '<span>Đoạn này nói gì, theo lời của bạn?</span>' + said + '<textarea class="z-area" rows="3" aria-label="Lời của bạn" placeholder="Viết bằng lời của bạn"></textarea>' + smp('Phần đối chiếu với đoạn gốc hiện ngay dưới lời bạn viết.'))
     + iff('askOpen', f'<section class="z-float z-ai" aria-label="Hỏi" style="position:absolute;z-index:7;left:8px;bottom:8px;width:360px"><div class="head">{icon("messages-square",16,style="color:var(--accent)")}<span style="flex:1">Hỏi</span>{ab(ibtn("minus","Thu gọn (Esc)",sm=True,size=14),"togAsk")}</div><div class="body"><label class="z-field"><input aria-label="Câu hỏi" placeholder="Hỏi về tài liệu trong project"></label>{smp("AI trích câu liên quan rồi hỏi lại một câu.")}</div></section>'))
readmenu = iff('readMenu', f'<div class="z-float z-menu" style="position:absolute;left:32px;bottom:32px;width:264px;z-index:8"><button class="item" onClick="{HP("readTo")}">{icon("list-checks")}Đánh dấu đã đọc tới đây</button><button class="item" onClick="{HP("readTog")}">{icon("undo-2")}{HP("readAct")}</button><button class="item" onClick="{HP("readSkip")}">{icon("circle-minus")}Bỏ qua trang này</button></div>')
hb = iff('hbar', f'<div class="z-float z-selbar" role="toolbar" aria-label="Sửa highlight" style="position:absolute;z-index:6;left:{HP("bx")}px;top:{HP("by")}px">' + ''.join(f'<button class="z-swatch" aria-label="Đổi sang {n}" title="{n.capitalize()}" onClick="{HP("c_"+c)}"><i style="background:var(--hl-{c})"></i></button>' for c, n in [('yellow','vàng'),('green','xanh lá'),('blue','xanh dương'),('pink','hồng')]) + '<span class="sep"></span>' + ab(ibtn('trash-2','Xóa highlight'),'del') + '</div>')
tips = iff('tip', f'<div class="z-tip" style="position:absolute;left:50%;bottom:24px;transform:translateX(-50%);z-index:6">{icon("scan-text",14)}Trang này đang được nhận dạng chữ</div>')
toast_ = iff('toast', f'<div style="position:absolute;left:0;right:0;bottom:16px;display:flex;justify-content:center;pointer-events:none;z-index:6"><div class="z-float z-toast" role="status" style="padding-right:14px">{icon("check",16,style="color:var(--success)")}<span>{HP("toast")}</span></div></div>')
back_ = iff('back', f'<div style="position:absolute;right:20px;bottom:16px;z-index:5"><button class="z-btn z-float" style="border-radius:14px" onClick="{HP("goBack")}">{icon("arrow-left",14)}{HP("backPage")}</button></div>')
menu_ = iff('menu', f'<div class="z-float z-menu" style="position:absolute;right:8px;bottom:32px;width:264px;z-index:8"><button class="item" onClick="{HP("fit")}">Vừa bề rộng</button><button class="item" onClick="{HP("real")}">Kích thước thật<span class="meta">100%</span></button><hr><div style="display:flex;align-items:center;justify-content:space-between;padding:4px 4px 4px 8px"><span>Màu trang</span><div class="z-seg"><button class="{HP("po")}" onClick="{HP("setO")}">Gốc</button><button class="{HP("ps")}" onClick="{HP("setS")}">Dịu</button><button class="{HP("pd")}" onClick="{HP("setD")}">Tối</button></div></div></div>')
st_ = (f'<div class="z-status pdf"><div class="grp" style="margin-left:-6px"><button class="{HP("outCls")}" aria-label="Mục lục" onClick="{HP("togOutline")}">{icon("list",14)}</button>{ab(read_btn(HP("readLbl")), "togRead")}{ab(ask_btn(), "togAsk")}{iff("ocrRunHere", "<span>Đang nhận dạng 128/340</span>")}{iff("ocrDoneHere", "<span>Đang nhận dạng 129/340</span>")}</div>'
       f'<div class="grp"><span>{HP("page")} / {HP("total")}</span></div><div class="grp"><button class="z-ibtn sm" aria-label="Thu nhỏ" onClick="{HP("zout")}">{icon("zoom-out",14)}</button><button class="z-btn ghost" style="height:20px;padding:0 6px;border-radius:4px;font:inherit" onClick="{HP("togMenu")}">{HP("pct")}</button><button class="z-ibtn sm" aria-label="Phóng to" onClick="{HP("zin")}">{icon("zoom-in",14)}</button></div></div>')
body2 = (f'<div class="z-win" style="height:100vh"><header class="z-title"><div style="display:flex;align-items:center;gap:6px;font-weight:600;padding-left:8px">{icon("library",16,style="color:var(--accent)")}Xác suất</div><span></span><div class="right" style="padding-right:8px"><button class="z-ibtn" aria-label="Đổi theme sáng hoặc tối" onClick="{HP("togTheme")}">{icon("moon")}</button></div></header>'
         f'<div class="z-body"><main class="z-panes"><section class="z-pane is-focused"><div class="z-tabs">{tabs2}</div><div class="z-content"><div style="position:absolute;inset:0;display:flex">{outl}<div ref="{HP("wellRef")}" style="flex:1;min-width:0;position:relative;overflow:hidden">{gt}{bt_}{dt_}{bar_}{hb}{aiui}{tips}{toast_}{back_}</div></div></div>{st_}{menu_}{readmenu}</section></main></div></div>')
PJS = r'''class Component extends DCLogic {
  state = { theme: 'light', doc: 'gt', zoom: 1.25, fit: true, outline: false, menu: false, page: { gt: 142, bt: 23, dt: 129 }, paper: { gt: 'original', bt: 'original', dt: 'original' }, last: 'yellow', bar: null, hbar: null, toast: '', tip: false, ai: null, ask: false, rm: false, st: {}, back: null, ocr: 'run',
    hls: [{ id: 1, page: 142, color: 'yellow', demo: true, rects: [] }], marks: [] };
  els = {}; well = null; seq = 2; timers = {};
  componentDidMount() {
    this.ro = new ResizeObserver(() => { if (this.state.fit) this.applyFit(); }); if (this.well) this.ro.observe(this.well); this.applyFit();
    this.keys = e => { const s = this.state; if (e.key === 'Escape') { if (s.ai || s.ask || s.rm) { e.stopPropagation(); this.setState({ ai: null, ask: false, rm: false }); } else { this.setState({ bar: null, hbar: null }); this.clear(); } } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'j') { e.preventDefault(); if (s.bar) this.openAi('J'); else this.setState({ ask: !s.ask, ai: null, bar: null }); } }; window.addEventListener('keydown', this.keys);
  }
  componentWillUnmount() { this.ro.disconnect(); window.removeEventListener('keydown', this.keys); Object.values(this.timers).forEach(clearTimeout); }
  later(k, f, ms) { clearTimeout(this.timers[k]); this.timers[k] = setTimeout(f, ms); }
  k() { const r = this.well.getBoundingClientRect(); return { r, k: r.width / this.well.offsetWidth || 1 }; }
  // Đổi zoom mà giữ nguyên dòng ở giữa màn hình
  setZoom(z, fit) {
    z = Math.max(.5, Math.min(2.5, z)); const el = this.els[this.state.doc]; if (!el || Math.abs(z - this.state.zoom) < .001) { this.setState({ fit }); return; }
    const mid = (el.scrollTop + el.clientHeight / 2) / this.state.zoom;
    this.setState({ zoom: z, fit, bar: null, hbar: null }, () => { el.scrollTop = mid * z - el.clientHeight / 2; });
  }
  applyFit() { if (this.well) this.setZoom(Math.min(1.25, (this.well.offsetWidth - 28) / 612), true); }
  pageAt(el) { const top = el.getBoundingClientRect(), y = top.top + top.height * .4; let n = null; el.querySelectorAll('[data-page]').forEach(p => { if (p.getBoundingClientRect().top <= y) n = +p.dataset.page; }); return n; }
  scrolled(e) {
    const s = this.state, el = e.currentTarget; if (el !== this.els[s.doc]) return; const n = this.pageAt(el), up = {};
    if (n && n !== s.page[s.doc]) up.page = { ...s.page, [s.doc]: n };
    if (s.bar || s.hbar) { up.bar = null; up.hbar = null; } if (s.ai) up.ai = null;
    if (s.back && !this.jumping && Math.abs(el.scrollTop - s.back.to) > 1400 * s.zoom) up.back = null; // chip tự ẩn khi đã cuộn khoảng 2 trang
    if (Object.keys(up).length) this.setState(up);
  }
  jump(n) {
    const el = this.els.gt, t = el.querySelector('[data-page="' + n + '"]'), { k } = this.k(); const from = el.scrollTop, page = this.state.page.gt; if (n === page) return;
    const to = from + (t.getBoundingClientRect().top - el.getBoundingClientRect().top) / k - 12;
    this.jumping = true; el.scrollTop = to; this.later('j', () => { this.jumping = false; }, 100);
    this.setState({ back: { top: from / this.state.zoom, page, to: el.scrollTop }, page: { ...this.state.page, gt: n }, bar: null, hbar: null });
  }
  lines(range, paper) { // gộp thành một khung mỗi dòng, tọa độ theo đơn vị trang
    const p = paper.getBoundingClientRect(), k = p.width / 612, out = [];
    [...range.getClientRects()].filter(r => r.width > 1 && r.height > 4).map(r => ({ x: (r.left - p.left) / k, y: (r.top - p.top) / k, r: (r.right - p.left) / k, b: (r.bottom - p.top) / k })).forEach(r => {
      const l = out.find(o => Math.min(o.b, r.b) - Math.max(o.y, r.y) > .5 * Math.min(o.b - o.y, r.b - r.y));
      if (l) { l.x = Math.min(l.x, r.x); l.r = Math.max(l.r, r.r); if (r.b - r.y < 30) { l.y = Math.min(l.y, r.y); l.b = Math.max(l.b, r.b); } } else out.push(r); });
    return out;
  }
  place(r, w) { const { r: o, k } = this.k(); const y = (r.top - o.top) / k - 44; return { x: Math.max(8, Math.min(this.well.offsetWidth - w - 8, (r.left - o.left) / k)), y: y < 6 ? (r.bottom - o.top) / k + 8 : y }; }
  up(e) {
    if (e.target.closest('button')) return; const cx = e.clientX, cy = e.clientY, target = e.target;
    this.later('s', () => {
      const s = this.state, sel = window.getSelection(), paper = target.closest && target.closest('[data-page]');
      if (s.doc === 'dt' && s.ocr === 'run') { if (paper) { this.setState({ tip: true }); this.later('tip', () => this.setState({ tip: false }), 1800); } return; }
      if (sel && !sel.isCollapsed && sel.rangeCount) {
        const range = sel.getRangeAt(0), node = range.startContainer.nodeType === 1 ? range.startContainer : range.startContainer.parentElement, pg = node.closest('[data-page]'); if (!pg) return;
        const rects = this.lines(range, pg); if (!rects.length) return; const R = [...range.getClientRects()].filter(r => r.width > 1), f = R[0]; this.anchor = { last: R[R.length - 1], paper: pg.getBoundingClientRect(), top: f.top }; this.text = String(sel).replace(/\s+/g, ' ').trim();
        this.setState({ bar: { ...this.place(f, 480), page: +pg.dataset.page, rects }, hbar: null }); return;
      }
      if (!paper) return; const p = paper.getBoundingClientRect(), k = p.width / 612, x = (cx - p.left) / k, y = (cy - p.top) / k;
      const hit = this.all().find(h => h.page === +paper.dataset.page && h.rects.some(r => x >= r.x && x <= r.r && y >= r.y - 2 && y <= r.b + 2));
      if (hit) { const r = hit.rects[0]; this.setState({ hbar: { ...this.place({ left: p.left + r.x * k, top: p.top + r.y * k, bottom: p.top + r.b * k }, 154), id: hit.id } }); }
    }, 0);
  }
  // Thẻ AI: ưu tiên lề phải của trang, rồi dưới đoạn, cuối cùng dính đáy pane
  openAi(kind) {
    const A = this.anchor, { r: o, k } = this.k(), W = this.well.offsetWidth, H = this.well.offsetHeight, right = (A.paper.right - o.left) / k + 12, top = (A.top - o.top) / k - 6, below = (A.last.bottom - o.top) / k + 10; let p;
    if (W < 480) p = { x: 0, y: null, w: W }; else if (right + 300 <= W) p = { x: right, y: Math.max(8, Math.min(top, H - 290)), w: Math.min(328, W - right - 12) }; else if (below + 280 <= H) p = { x: Math.max(8, Math.min((A.last.right - o.left) / k - 328, W - 336)), y: below, w: 328 }; else p = { x: Math.max(8, W - 336), y: null, w: 328 };
    if (kind === 'J') p = { x: 8, y: null, w: Math.min(360, W - 16) };   // tự gõ: luôn mở từ nút Hỏi
    const t = this.text.length > 90 ? this.text.slice(0, 88) + '…' : this.text, s = this.state;
    this.setState({ ai: { kind, p, t, page: s.bar.page, y: s.bar.rects[0].y }, bar: null, ask: false }); this.clear();
  }
  foldAi() { this.setState({ ai: null }); }
  all() { return this.state.hls; }
  say(t) { this.setState({ toast: t }); this.later('t', () => this.setState({ toast: '' }), 2200); }
  clear() { const s = window.getSelection(); s && s.removeAllRanges(); }
  pick(d) { this.clear(); this.setState({ doc: d, ai: null, ask: false, rm: false, toast: '', bar: null, hbar: null, tip: false, menu: false, back: null }); if (d === 'dt' && this.state.ocr === 'run') this.later('ocr', () => this.setState({ ocr: 'done', tip: false }), 4000); }
  css(o) { return Object.fromEntries(Object.entries(o)); }
  renderVals() {
    const s = this.state, D = { gt: ['Giáo trình Xác suất', 420], bt: ['Bài tập có lời giải', 156], dt: ['Đề thi các năm (scan)', 340] };
    const n0 = s.page[s.doc], base = s.doc === 'bt' || s.doc === 'gt' && n0 <= 142, rs = s.st[s.doc + n0] || (n0 <= (s.st[s.doc + 'to'] || 0) || base ? 'Đã đọc' : 'Chưa đọc'), setRead = x => this.setState({ st: { ...s.st, [s.doc + n0]: x }, rm: false }), a = s.ai || { p: {} };
    const v = { readLbl: rs, readAct: rs === 'Đã đọc' ? 'Trang này chưa đọc' : 'Trang này đã đọc', readMenu: s.rm, readTo: () => this.setState({ st: { ...s.st, [s.doc + n0]: undefined, [s.doc + 'to']: n0 }, rm: false }), readTog: () => setRead(rs === 'Đã đọc' ? 'Chưa đọc' : 'Đã đọc'), readSkip: () => setRead('Bỏ qua'),
      aD: a.kind === 'D', aU: a.kind === 'U', aK: a.kind === 'K', aJ: a.kind === 'J', aiText: a.t || '', ax: a.p.x || 0, ay: a.p.y == null ? 'auto' : a.p.y + 'px', ab: a.p.y == null ? '8px' : 'auto', aw: a.p.w || 328, askOpen: s.ask,
      theme: s.theme, zoom: s.zoom, pct: Math.round(s.zoom * 100) + '%', page: s.page[s.doc], total: D[s.doc][1], outline: s.outline, isGt: s.doc === 'gt', notGt: s.doc !== 'gt', menu: s.menu, toast: s.toast, tip: s.tip,
      bar: !!s.bar, hbar: !!s.hbar, bx: (s.bar || s.hbar || {}).x || 0, by: (s.bar || s.hbar || {}).y || 0, lastCol: 'var(--hl-' + s.last + ')', back: !!s.back && s.doc === 'gt', backPage: s.back ? 'Quay lại tr. ' + s.back.page : '',
      ocrRun: s.ocr === 'run', ocrDone: s.ocr === 'done', ocrRunHere: s.doc === 'dt' && s.ocr === 'run', ocrDoneHere: s.doc === 'dt' && s.ocr === 'done', scanSel: s.ocr === 'run' ? 'none' : 'text',
      wellRef: this.wr ||= el => { this.well = el; }, outCls: 'z-ibtn sm' + (s.outline ? ' is-on' : ''),
      tabs: Object.keys(D).map(d => ({ name: D[d][0], cls: 'z-tab' + (d === s.doc ? ' is-active' : ''), pick: () => this.pick(d) })),
      onScroll: this.os ||= e => this.scrolled(e), onUp: this.ou ||= e => this.up(e), onDown: this.od ||= e => { if (e.target.closest('button')) return; if (this.state.bar || this.state.hbar || this.state.menu || this.state.rm || this.state.ai) this.setState({ bar: null, hbar: null, menu: false, rm: false, ai: null }); },
      togTheme: () => { const t = s.theme === 'light' ? 'dark' : 'light', p = t === 'dark' ? 'dark' : 'original'; this.setState({ theme: t, paper: { gt: p, bt: p, dt: 'original' } }); }, togOutline: () => this.setState({ outline: !s.outline, bar: null, hbar: null }), togMenu: () => this.setState({ menu: !s.menu }),
      zin: () => this.setZoom(s.zoom + .1, false), zout: () => this.setZoom(s.zoom - .1, false), fit: () => { this.setState({ menu: false }); this.applyFit(); }, real: () => { this.setState({ menu: false }); this.setZoom(1, false); },
      goBack: () => { this.els.gt.scrollTop = s.back.top * s.zoom; this.setState({ back: null }); },
      mark: () => { this.setState({ hls: [...s.hls, { id: this.seq++, page: s.bar.page, color: s.last, rects: s.bar.rects }], bar: null }); this.clear(); },
      quote: () => { this.setState({ marks: [...s.marks, { page: s.bar.page, y: s.bar.rects[0].y }], bar: null }); this.clear(); this.say('Đã trích vào Kỳ vọng có điều kiện'); },
      aiD: () => this.openAi('D'), aiU: () => this.openAi('U'), aiK: () => this.openAi('K'), foldAi: () => this.foldAi(), togAsk: () => s.bar ? this.openAi('J') : this.setState({ ask: !s.ask, ai: null, rm: false }), togRead: () => this.setState({ rm: !s.rm, ask: false }),
      copy: () => { const t = String(window.getSelection()); const done = () => this.say('Đã copy'); navigator.clipboard ? navigator.clipboard.writeText(t).then(done, () => this.say('Trình duyệt không cho copy ở đây')) : this.say('Trình duyệt không cho copy ở đây'); this.setState({ bar: null }); },
      del: () => this.setState({ hls: s.hls.filter(h => h.id !== s.hbar.id), hbar: null }) };
    for (const c of ['yellow', 'green', 'blue', 'pink']) v['c_' + c] = () => this.setState({ hls: s.hls.map(h => h.id === s.hbar.id ? { ...h, color: c } : h), last: c, hbar: null });
    for (const d of Object.keys(D)) { v['ref_' + d] = (this['r_' + d] ||= el => { this.els[d] = el; }); v['vis_' + d] = d === s.doc ? 'visible' : 'hidden'; v['paper_' + d] = s.paper[d]; }
    for (const [k, p] of [['O', 'original'], ['S', 'soft'], ['D', 'dark']]) { v['set' + k] = () => this.setState({ paper: { ...s.paper, [s.doc]: p } }); v['p' + k.toLowerCase()] = s.paper[s.doc] === p ? 'is-on' : ''; }
    for (const n of [142, 143, 160, 188]) { v['go' + n] = () => this.jump(n); v['o' + n] = 'z-row' + (s.page.gt === n ? ' is-selected' : ''); }
    for (const n of [142, 143, 160, 188, 23, 129]) {
      v['hl' + n] = s.hls.filter(h => h.page === n).flatMap(h => h.rects.map(r => ({ css: 'position:absolute;z-index:-1;pointer-events:none;border-radius:2px;left:' + r.x.toFixed(1) + 'px;top:' + (r.y - 1).toFixed(1) + 'px;width:' + (r.r - r.x).toFixed(1) + 'px;height:' + (r.b - r.y + 2).toFixed(1) + 'px;background:var(--hl-' + h.color + ')' })));
      v['mk' + n] = s.marks.filter(m => m.page === n).map(m => ({ css: 'position:absolute;left:30px;top:' + m.y.toFixed(1) + 'px' }));
    }
    return v;
  }
}'''.replace("  css(o) { return Object.fromEntries(Object.entries(o)); }\n", '').replace("hls: [{ id: 1, page: 142, color: 'yellow', demo: true, rects: [] }]", "hls: []")
write('pdf/Prototype', 'Bản chạy thử màn đọc', 1200, 800, body2, theme='{{ theme }}', script=PJS, fluid=True, helmet='.z ::selection{background:color-mix(in srgb,var(--accent) 28%,transparent)}')
