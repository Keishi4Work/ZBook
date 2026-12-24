# Chạy từ library.py. Bản chạy thử của tab Project: kéo xếp file, thêm, gỡ và hoàn tác, đổi tên, mở nhanh, đổi project, Đọc tiếp.
def P(s): return '{{ ' + s + ' }}'
def sif(k, b, d='false'): return f'<sc-if value="{P(k)}" hint-placeholder-val="{P(d)}">{b}</sc-if>'
NEW = 'Quá trình ngẫu nhiên'
pfiles = [{'id': p[0], 'kind': 'pdf', 'pages': p[1], 'read': p[2], 'meta': pdf_meta(p, 128) if not p[0].startswith('Đề thi') else '128/340'} for p in PDFS] + [{'id': NEW, 'kind': 'pdf', 'pages': 190, 'read': 0, 'meta': ''}] + [{'id': n, 'kind': 'note', 'pages': 0, 'read': 0, 'meta': ''} for n in NOTES]
def prows(lst, kind):
    return (f'<sc-for list="{P(lst)}" as="f" hint-placeholder-count="6"><div class="{P("f.cls")}" style="position:absolute;left:0;right:0;top:0;width:auto;transform:translateY({P("f.y")}px);opacity:{P("f.op")};pointer-events:{P("f.pe")};transition:transform 160ms cubic-bezier(.4,0,.2,1),opacity 120ms linear" onPointerDown="{P("f.down")}">'
            + sif('f.normal', f'<button class="lhit" title="Alt ↑ ↓ để xếp, F2 đổi tên, Del để gỡ" onClick="{P("f.open")}" onKeyDown="{P("f.key")}">{kind_icon(kind)}<span class="name ell" style="flex:1">{P("f.label")}</span><span class="meta" style="display:inline-flex;align-items:center;gap:5px">' + sif('f.busy', f'<span class="z-spin" style="display:inline-flex">{icon("loader-circle",14)}</span>') + f'{P("f.meta")}</span></button><button class="z-ibtn sm dots" aria-label="Thao tác" onClick="{P("f.menu")}">{icon("ellipsis")}</button>', 'true')
            + sif('f.editing', f'{kind_icon(kind)}<input class="lname" aria-label="Tên mới" ref="{P("nameRef")}" value="{P("draft")}" onChange="{P("setDraft")}" onKeyDown="{P("draftKey")}" onBlur="{P("draftEnd")}">') + '</div></sc-for>')
def pgroup(label, k, add, addfn):
    return (f'<div><div class="z-group"><button style="display:flex;align-items:center;gap:4px;height:100%;flex:1;font:inherit" onClick="{P(k+".fold")}"><span style="display:inline-flex;transform:rotate({P(k+".rot")}deg);transition:transform 160ms cubic-bezier(.4,0,.2,1)">{icon("chevron-down",14)}</span><span>{label}</span><span class="n num">{P(k+".n")}</span></button><button class="z-ibtn sm" aria-label="{add}" title="{add}" onClick="{P(addfn)}">{icon("plus",14)}</button></div>'
            f'<div ref="{P(k+".ref")}" style="position:relative;margin:0 6px;height:{P(k+".h")}px;overflow:{P(k+".ov")};transition:height 160ms cubic-bezier(.4,0,.2,1)">{prows(k+".rows", "pdf" if k=="gp" else "note")}'
            + sif(k+'.line', f'<div style="position:absolute;left:0;right:0;top:{P(k+".ly")}px;height:2px;border-radius:1px;background:var(--accent);transition:top 80ms linear;pointer-events:none"><i style="position:absolute;left:-3px;top:-2.5px;width:7px;height:7px;border-radius:50%;background:var(--bg-chrome);box-shadow:inset 0 0 0 2px var(--accent)"></i></div>') + '</div></div>')
pside = (f'<nav class="z-side" aria-label="Tài liệu trong project"><div style="padding:8px"><button class="z-field quiet" onClick="{P("openOmni")}">{icon("search")}<span class="ell" style="flex:1">Tìm trong project</span></button></div><div style="flex:1;min-height:0;overflow:auto">'
    + sif('full', f'<div style="display:flex;flex-direction:column;gap:6px;padding:4px 14px 10px"><div style="display:flex;justify-content:space-between" class="t-small ter num"><span>Đã đọc {P("sumRead")}/{P("sumAll")} trang</span><span>{P("sumPct")}%</span></div><span class="z-prog"><i style="width:{P("sumPct")}%;transition:width 200ms cubic-bezier(.4,0,.2,1)"></i></span></div>'
      f'<div style="display:flex;flex-direction:column;gap:12px">{pgroup("PDF","gp","Thêm PDF","addPdf")}{pgroup("Ghi chú","gn","Ghi chú mới","addNote")}</div>', 'true')
    + sif('empty', empty_body.replace(link('chọn file'), 'chọn file').replace('<button ', f'<button onClick="{P("onlyA")}" '))
    + f'</div><div class="foot"><span style="flex:1">Kéo hàng để xếp thứ tự</span><button class="z-ibtn sm" aria-label="Đổi giao diện sáng hoặc tối" onClick="{P("toggleTheme")}">{icon("moon",14)}</button></div></nav>')
# trang tổng quan: gắn nút thật
hp = home().replace(link('Xem tiến độ'), '').replace('height:36px;align-self:stretch"', f'height:36px;align-self:stretch" onClick="{P("resume")}"').replace('data-paper="original"', f'data-paper="{P("paper")}"')
hp = hp.replace(f'Đã đọc {vn(READ)}/{vn(TOTAL)} trang.', f'Đã đọc {P("sumRead")}/{P("sumAll")} trang.')
last_ = pline(TK, 'Chưa bắt đầu, 288 trang'); hp = hp.replace(last_, last_ + pline(NEW, 'Chưa bắt đầu, 190 trang', blank=True))  # hàng cho file được thêm lúc chạy thử
hp = re.sub(r'<button class="z-row " style="height:36px', f'<button class="z-row " data-x style="height:36px', hp)
for i in range(10): hp = hp.replace(' data-x style="', f' onClick="{P(f"go{i}")}" style="order:{P(f"or{i}")};display:{P(f"di{i}")};', 1)
other = f'<div style="position:absolute;inset:0;overflow:auto;background:var(--bg-sunken)"><div style="display:flex;justify-content:center;padding:12px 0"><article class="z-paper" data-paper="{P("paper")}"><h2>{P("curLabel")}</h2><p>Bản chạy thử chỉ có nội dung mẫu cho Giáo trình Xác suất, Bài tập có lời giải và ghi chú Kỳ vọng có điều kiện.</p></article></div></div>'
sheet = lambda b: '<div style="position:absolute;inset:0;overflow:auto;background:var(--bg-sunken)"><div style="display:flex;justify-content:center;padding:12px 0">' + b.replace('data-paper="original"', f'data-paper="{P("paper")}"') + '</div></div>'
scroll = lambda b: f'<div style="position:absolute;inset:0;overflow:auto">{b}</div>'
ptab = (f'<sc-for list="{P("tabs")}" as="t" hint-placeholder-count="1"><div class="{P("t.cls")}"><button style="display:flex;align-items:center;gap:6px;min-width:0;height:100%" onClick="{P("t.pick")}">{sif("t.pdf", kind_icon("pdf",14), "true")}{sif("t.note", kind_icon("note",14))}<span class="ell">{P("t.label")}</span></button><button class="z-ibtn sm x" aria-label="Đóng tab" onClick="{P("t.close")}">{icon("x",12)}</button></div></sc-for>')
pmain = ('<main class="z-panes" ref="' + P('mainRef') + '">'
    + sif('showHome', f'<section class="z-pane is-focused"><div class="z-content" style="overflow:auto">{hp}<div style="height:40px"></div></div></section>', 'true')
    + sif('showFile', f'<section class="z-pane is-focused" style="flex:55 1 0"><div class="z-tabs">{ptab}</div><div class="z-content">{sif("isGt", sheet(paper_expectation(quoted=False)))}{sif("isBt", sheet(paper_exercise()))}{sif("isKv", scroll(note_expectation(caret=False)))}{sif("isPdf", other)}{sif("isNote", scroll(f"<div class={Q}z-note{Q}><h1>{P(chr(99)+chr(117)+chr(114)+chr(76)+chr(97)+chr(98)+chr(101)+chr(108))}</h1><p class={Q}hint{Q}>Viết gì đó…</p></div>"))}</div><div class="z-status"><span>{P("status")}</span></div></section>')
    + sif('showRight', f'<div class="z-divider"></div><section class="z-pane" style="flex:45 1 0"><div class="z-tabs"><div class="z-tab is-active">{kind_icon("note",14)}<span class="ell">{KV}</span><button class="z-ibtn sm x" aria-label="Đóng tab" onClick="{P("closeRight")}">{icon("x",12)}</button></div></div><div class="z-content">{scroll(note_expectation(caret=False))}</div><div class="z-status"><span>Đã lưu</span></div></section>')
    + sif('empty', main_area(center('library', 'Giải tích 1 chưa có tài liệu', 'Thả PDF vào bất kỳ đâu trong cửa sổ này. Bạn cũng có thể viết ghi chú trước rồi thêm PDF sau.', '')))
    + sif('overMain', '<div class="z-drop" style="inset:0;pointer-events:none"><span>' + icon('book-open') + 'Mở tại đây</span></div>') + '</main>')
pomni = sif('omni', f'<button aria-label="Đóng bảng mở nhanh" onClick="{P("closeOmni")}" style="position:absolute;inset:0;z-index:7;width:100%"></button><div class="z-float" role="dialog" aria-label="Mở nhanh" style="position:absolute;z-index:8;top:40px;left:50%;width:560px;max-width:calc(100% - 32px);transform:translateX(-50%);padding:8px;display:flex;flex-direction:column;gap:6px">'
    f'<label class="z-field">{icon("search")}<input aria-label="Tên file" placeholder="Tìm hoặc mở file, gõ &gt; để chạy lệnh" ref="{P("omniRef")}" value="{P("q")}" onChange="{P("setQ")}" onKeyDown="{P("omniKey")}"></label>'
    + sif('none', '<div class="sec" style="padding:8px 10px">Không có file nào tên như vậy.</div>')
    + f'<div style="display:flex;flex-direction:column;gap:1px"><sc-for list="{P("hits")}" as="h" hint-placeholder-count="7"><button class="{P("h.cls")}" style="height:32px" onClick="{P("h.run")}" onPointerMove="{P("h.over")}">{sif("h.pdf", kind_icon("pdf"), "true")}{sif("h.note", kind_icon("note"))}{sif("h.find", icon("scan-search"))}{sif("h.add", icon("plus"))}{sif("h.cmd", icon("command"))}<span class="name ell" style="font-weight:400;white-space:pre"><sc-for list="{P("h.parts")}" as="s" hint-placeholder-count="1"><span class="{P("s.c")}">{P("s.t")}</span></sc-for></span><span class="meta">{P("h.meta")}</span></button></sc-for></div>'
    f'<div class="t-small ter" style="display:flex;gap:16px;padding:6px 10px 2px;border-top:1px solid var(--border-subtle)">{hint(["↑", "↓"], "Chọn")}{hint(["Enter"], "Mở")}<span style="flex:1"></span>{hint(["&gt;"], "Lệnh")}</div></div>')
def mi(ic, t, fn, k='', cls=''): return f'<button class="item" style="{cls}" onClick="{P(fn)}">{icon(ic)}<span class="ell">{t}</span>{f"<span class={Q}meta{Q}>{k}</span>" if k else ""}</button>'
back_ = lambda fn: f'<button aria-label="Đóng menu" onClick="{P(fn)}" style="position:absolute;inset:0;z-index:7;width:100%"></button>'
pmenu = sif('menuOn', back_('closeMenu') + f'<div class="z-float z-menu" role="menu" style="position:absolute;z-index:8;left:222px;top:{P("menuY")}px;width:230px">{mi("arrow-up","Đưa lên","mUp","Alt ↑")}{mi("arrow-down","Đưa xuống","mDown","Alt ↓")}<hr>{mi("pen-line","Đổi tên","mRename","F2")}<hr>{sif("menuPdf", mi("x","Gỡ khỏi project","mRemove","Del"), "true")}{sif("menuNote", mi("trash-2","Chuyển vào Thùng rác","mRemove","Del","color:var(--danger)"))}</div>')
def pj(name, sub, pct, k): return f'<button class="item" style="height:44px;gap:10px" onClick="{P(k+".pick")}"><span style="width:16px;color:var(--accent)">{sif(k+".on", icon("check"), "true")}</span><span style="flex:1;display:flex;flex-direction:column"><span>{name}</span><span class="t-small ter">{sub}</span></span><span class="t-small ter num">{pct}</span></button>'
pproj = sif('projOn', back_('closeProj') + f'<div class="z-float z-menu" role="menu" style="position:absolute;z-index:8;left:8px;top:38px;width:320px">{pj("Xác suất", "6 PDF, 4 ghi chú", "19%", "pa")}{pj("Giải tích 1", "Chưa có tài liệu", "", "pb")}{sif("full", "<hr>" + mi("house", "Tổng quan của Xác suất", "goHome"), "true")}</div>')
ptoast = sif('toastOn', f'<div style="position:absolute;z-index:6;bottom:42px;left:calc(128px + 50%);transform:translateX(-50%)"><div class="z-float z-toast" role="status">{icon("check",16,style="color:var(--success)")}<span style="white-space:nowrap">{P("toast")}</span>{sif("canUndo", f"<button class={Q}z-btn ghost{Q} style={Q}color:var(--accent){Q} onClick={Q}{P(chr(117)+chr(110)+chr(100)+chr(111))}{Q}>Hoàn tác</button>")}<button class="z-ibtn sm" aria-label="Đóng" onClick="{P("closeToast")}">{icon("x",14)}</button></div></div>')
pghost = sif('dragOn', f'<div class="z-ghost" style="left:{P("gx")}px;top:{P("gy")}px;pointer-events:none">{sif("dragPdf", kind_icon("pdf"), "true")}{sif("dragNote", kind_icon("note"))}{P("dragLabel")}</div>')
pbar = (f'<header class="z-title"><button class="z-btn ghost" style="font-weight:600;justify-self:start" onClick="{P("openProj")}">{icon("library",16,style="color:var(--accent)")}{P("projName")}{icon("chevron-down",14)}</button>'
    f'<button class="z-field quiet" style="height:26px;justify-content:center;font-size:12px" onClick="{P("openOmni")}">{icon("search",14)}<span>Tìm hoặc mở file</span><span class="t-small ter">Ctrl P</span></button><div class="right"></div></header>')
plib = f'<div class="z-win" ref="{P("rootRef")}" style="height:100vh;user-select:none">{pbar}<div class="z-body">{pside}{pmain}</div>{pomni}{pmenu}{pproj}{ptoast}{pghost}</div>'
PJS = r'''const FILES = __FILES__, NEW = '__NEW__', STEP = 29;
const by = Object.fromEntries(FILES.map(f => [f.id, f]));
const plain = s => s.normalize('NFD').replace(/[\u0300-\u036f]/g, '').replace(/đ/g, 'd').replace(/Đ/g, 'D').toLowerCase();
const vn = n => String(n).replace(/\B(?=(\d{3})+$)/g, '.');
const GT = 'Giáo trình Xác suất', BT = 'Bài tập có lời giải', KV = 'Kỳ vọng có điều kiện';
// Khớp: chuỗi liền trước, rồi chữ đầu của từng từ. Trả về chỉ số ký tự khớp, hoặc null. NFC nên bỏ dấu không đổi độ dài.
function match(name, q) {
  const n = plain(name.normalize('NFC')), k = plain(q).trim(); if (!k) return { s: 0, at: [] };
  const i = n.indexOf(k); if (i >= 0) return { s: i ? 2 : 1, at: [...k].map((_, j) => i + j) };
  const at = []; let j = 0; const c = k.replace(/\s/g, '');
  for (let x = 0; x < n.length && j < c.length; x++) if ((x === 0 || n[x - 1] === ' ') && n[x] === c[j]) { at.push(x); j++; }
  return j === c.length ? { s: 3, at } : null;
}
class Component extends DCLogic {
  state = { theme: 'light', proj: 'a', order: { pdf: FILES.filter(f => f.kind === 'pdf' && f.id !== NEW).map(f => f.id), note: FILES.filter(f => f.kind === 'note').map(f => f.id) }, extra: [], label: {}, fold: { pdf: false, note: false },
    home: true, tabs: [], cur: null, right: false, recent: [BT, KV, GT, 'Probability notes', 'Câu hỏi chưa rõ', 'Bài giảng tuần 5', 'Các phân phối hay gặp', 'Luật số lớn', 'Đề thi các năm (scan)', 'Thống kê nhập môn'],
    drag: null, ins: null, over: false, menu: null, projMenu: false, omni: false, q: '', sel: 0, toast: null, edit: null, draft: '', busy: null };
  els = {}; dragged = false;
  componentDidMount() { this.key = e => { if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'p') { e.preventDefault(); this.setState({ omni: !this.state.omni, q: '', sel: 0, menu: null, projMenu: false }); } if (e.key === 'Escape') this.setState({ menu: null, projMenu: false }); }; window.addEventListener('keydown', this.key); }
  componentWillUnmount() { window.removeEventListener('keydown', this.key); this.stop && this.stop(); clearTimeout(this.t1); clearInterval(this.t2); }
  pt(e, el) { const r = el.getBoundingClientRect(), k = r.width / el.offsetWidth || 1; return { x: (e.clientX - r.left) / k, y: (e.clientY - r.top) / k, w: el.offsetWidth, h: el.offsetHeight }; }
  name(id) { return this.state.label[id] || id; }
  kind(id) { return this.state.extra.includes(id) ? 'note' : by[id].kind; }
  say(text, undo) { clearTimeout(this.t1); this.setState({ toast: { text, undo } }); this.t1 = setTimeout(() => this.setState({ toast: null }), 8000); }
  open(id) {
    const s = this.state, recent = [s.home ? null : s.cur, id, ...s.recent].filter((x, i, a) => x && a.indexOf(x) === i);
    if (id === KV && s.right) { this.setState({ omni: false }); return; }
    this.setState({ home: false, tabs: s.tabs.includes(id) ? s.tabs : [...s.tabs, id], cur: id, recent, omni: false, q: '' });
  }
  close(id) { const s = this.state, tabs = s.tabs.filter(t => t !== id); this.setState({ tabs, cur: s.cur === id ? tabs[tabs.length - 1] || null : s.cur, home: !tabs.length, right: tabs.length ? s.right : false }); }
  move(id, d) { const k = this.kind(id), a = [...this.state.order[k]], i = a.indexOf(id), j = Math.max(0, Math.min(a.length - 1, i + d)); a.splice(i, 1); a.splice(j, 0, id); this.setState({ order: { ...this.state.order, [k]: a }, menu: null }); }
  remove(id) {
    const s = this.state, k = this.kind(id), snap = { order: s.order, tabs: s.tabs, cur: s.cur, home: s.home, right: s.right }, tabs = s.tabs.filter(t => t !== id);
    this.setState({ order: { ...s.order, [k]: s.order[k].filter(x => x !== id) }, tabs, cur: s.cur === id ? tabs[tabs.length - 1] || null : s.cur, home: s.home || !tabs.length, right: s.right && id !== KV && tabs.length > 0, menu: null });
    if (k === 'pdf') this.say('Đã gỡ ' + this.name(id) + '. File gốc vẫn còn trên máy.', snap); else this.say('Đã chuyển ' + this.name(id) + ' vào Thùng rác', null);
  }
  addPdf() {
    const s = this.state;
    if (s.order.pdf.includes(NEW)) { this.say(NEW + ' đã có trong project', null); return; }
    this.setState({ order: { ...s.order, pdf: [...s.order.pdf, NEW] }, fold: { ...s.fold, pdf: false }, busy: { text: 'Đang kiểm tra', n: 0 } }); this.say('Đã thêm ' + NEW, null);
    clearInterval(this.t2); let n = 0; this.t2 = setInterval(() => { n += n ? 6 : 1; if (n >= 190) { clearInterval(this.t2); this.setState({ busy: null }); } else this.setState({ busy: { text: n + '/190', n } }); }, 350);
  }
  addNote() { const s = this.state; let id = 'Ghi chú mới', i = 2; while (s.order.note.includes(id) || s.extra.includes(id)) id = 'Ghi chú mới ' + i++; this.setState({ extra: [...s.extra, id], order: { ...s.order, note: [...s.order.note, id] }, fold: { ...s.fold, note: false }, edit: id, draft: id }); }
  endEdit(keep) { const s = this.state; if (!s.edit) return; const v = s.draft.trim(); this.setState({ edit: null, label: keep && v ? { ...s.label, [s.edit]: v } : s.label }); }
  start(e, id) {
    if (e.button || this.state.edit || e.target.closest('.dots')) return; const sx = e.clientX, sy = e.clientY, k = this.kind(id); this.dragged = false; this.stop && this.stop();
    const spot = ev => { const el = this.els[k], m = this.pt(ev, el), n = this.state.order[k].length; return m.x > -10 && m.x < m.w + 10 && m.y > -20 && m.y < m.h + 20 ? Math.max(0, Math.min(n, Math.round(m.y / STEP))) : null; };
    const inMain = ev => { const m = this.pt(ev, this.els.main); return m.x > 0 && m.x < m.w && m.y > 0 && m.y < m.h; };
    const mv = ev => { if (!this.dragged && Math.hypot(ev.clientX - sx, ev.clientY - sy) < 4) return; this.dragged = true; const r = this.pt(ev, this.els.root); this.setState({ drag: { id, x: Math.min(r.x + 10, r.w - 220), y: r.y + 8 }, ins: spot(ev), over: inMain(ev) }); };
    const done = ok => ev => { this.stop(); const at = this.state.ins; if (ok && this.dragged) { if (at !== null) { const a = this.state.order[k], i = a.indexOf(id); this.move(id, (at > i ? at - 1 : at) - i); } else if (this.state.over) this.open(id); } this.setState({ drag: null, ins: null, over: false }); setTimeout(() => { this.dragged = false; }, 0); };
    const up = done(true), no = done(false), esc = ev => { if (ev.key === 'Escape') no(ev); };
    window.addEventListener('pointermove', mv); window.addEventListener('pointerup', up); window.addEventListener('pointercancel', no); window.addEventListener('keydown', esc, true);
    this.stop = () => { window.removeEventListener('pointermove', mv); window.removeEventListener('pointerup', up); window.removeEventListener('pointercancel', no); window.removeEventListener('keydown', esc, true); this.stop = null; };
  }
  hits() {
    const s = this.state, q = s.q, all = [...s.order.pdf, ...s.order.note], plainHit = (t, x) => ({ parts: [{ t, c: '' }], ...x });
    if (q.startsWith('>')) { const c = q.slice(1);
      return [['Ghi chú mới', 'Ctrl N', () => { this.setState({ omni: false }); this.addNote(); }], ['Thêm PDF vào project', '', () => { this.setState({ omni: false }); this.addPdf(); }], ['Về trang tổng quan', '', () => this.setState({ omni: false, home: true })], ['Đổi giao diện sáng hoặc tối', '', () => this.setState({ omni: false, theme: s.theme === 'light' ? 'dark' : 'light' })]].filter(x => match(x[0], c)).map(x => plainHit(x[0], { cmd: true, meta: x[1], run: x[2] })); }
    const rank = id => { const i = s.recent.indexOf(id); return i < 0 ? 99 : i; }, open = id => !s.home && (id === s.cur || (id === KV && s.right));
    const f = all.map(id => ({ id, m: match(this.name(id), q) })).filter(x => x.m).sort((a, b) => a.m.s - b.m.s || (q ? 0 : open(a.id) - open(b.id)) || rank(a.id) - rank(b.id)).slice(0, 8).map(({ id, m }) => ({ pdf: this.kind(id) === 'pdf', note: this.kind(id) === 'note', meta: open(id) ? 'Đang mở' : { [GT]: 'tr. 142', [BT]: 'tr. 23', 'Probability notes': 'tr. 47' }[id] || '', run: () => this.open(id),
      parts: [...this.name(id).normalize('NFC')].map((t, i) => ({ t, c: m.at.includes(i) ? 'hit' : '' })) }));
    if (q.trim()) { f.push(plainHit('Tìm “' + q.trim() + '” trong nội dung', { find: true, meta: 'Ctrl Shift F', run: () => { this.setState({ omni: false }); this.say('Từ khóa được chuyển sang Tìm trong project', null); } }));
      if (f.length === 1) { this.noHit = true; f.push(plainHit('Tạo ghi chú “' + q.trim() + '”', { add: true, meta: '', run: () => { const t = q.trim(); this.setState({ extra: [...s.extra, t], order: { ...s.order, note: [...s.order.note, t] }, omni: false, home: false, tabs: [...s.tabs, t], cur: t }); } })); } }
    return f;
  }
  renderVals() {
    const s = this.state; this.noHit = false; const hits = this.hits(), sel = Math.min(s.sel, hits.length - 1), full = s.proj === 'a';
    const grp = (k, all) => { const o = s.order[k], fold = s.fold[k], line = !!s.drag && s.ins !== null && this.kind(s.drag.id) === k;
      return { n: o.length, h: fold ? 0 : o.length * STEP, rot: fold ? -90 : 0, ov: fold ? 'hidden' : 'visible', fold: () => this.setState({ fold: { ...s.fold, [k]: !fold } }), line, ly: line ? s.ins * STEP - 1.5 : 0, ref: this['ref_' + k] ||= el => { this.els[k] = el; },
        rows: all.map(id => { const i = o.indexOf(id), gone = i < 0; if (!gone) (this.last ||= {})[id] = i; const busy = id === NEW && s.busy;
          return { label: this.name(id), y: (gone ? (this.last || {})[id] || 0 : i) * STEP, op: gone || fold ? 0 : s.drag && s.drag.id === id ? .5 : 1, pe: gone || fold ? 'none' : 'auto', normal: s.edit !== id, editing: s.edit === id, busy: !!busy || id === 'Đề thi các năm (scan)', meta: busy ? busy.text : k === 'pdf' && by[id] ? by[id].meta : '',
            cls: 'z-row lr' + (!s.home && s.cur === id ? ' is-selected' : !s.home && (s.tabs.includes(id) || (id === KV && s.right)) ? ' is-open' : '') + (s.menu && s.menu.id === id ? ' is-hover' : ''), down: e => this.start(e, id), open: () => { if (!this.dragged) this.open(id); },
            menu: e => { const r = this.pt(e, this.els.root); this.setState({ menu: { id, y: Math.min(r.y + 14, r.h - 200) } }); },
            key: e => { if (e.altKey && (e.key === 'ArrowUp' || e.key === 'ArrowDown')) { e.preventDefault(); this.move(id, e.key === 'ArrowUp' ? -1 : 1); } else if (e.key === 'F2') { e.preventDefault(); this.setState({ edit: id, draft: this.name(id) }); } else if (e.key === 'Delete') this.remove(id); } }; }) }; };
    const P_ = FILES.filter(f => f.kind === 'pdf').map(f => f.id), N_ = [...FILES.filter(f => f.kind === 'note').map(f => f.id), ...s.extra], sum = k => s.order.pdf.reduce((a, id) => a + by[id][k], 0), read = sum('read'), all = sum('pages');
    const go = Object.fromEntries([...P_, KV, 'Câu hỏi chưa rõ', 'Các phân phối hay gặp'].flatMap((id, i) => { const o = s.order[by[id].kind].indexOf(id); return [['go' + i, () => this.open(id)], ['or' + i, i < 7 ? o : i], ['di' + i, o < 0 ? 'none' : 'flex']]; }));
    const c = s.cur, k = c && this.kind(c), show = full && !s.home && !!c, m = s.menu;
    return { ...go, theme: s.theme, paper: s.theme === 'dark' ? 'dark' : 'original', full, empty: !full, projName: full ? 'Xác suất' : 'Giải tích 1', sumRead: vn(read), sumAll: vn(all), sumPct: all ? Math.round(read * 100 / all) : 0, gp: grp('pdf', P_), gn: grp('note', N_),
      rootRef: this.r1 ||= el => { this.els.root = el; }, mainRef: this.r2 ||= el => { this.els.main = el; }, omniRef: this.r3 ||= el => { if (el) el.focus(); }, nameRef: this.r4 ||= el => { if (el) { el.focus(); el.select(); } },
      showHome: full && !show, showFile: show, showRight: show && s.right, isGt: c === GT, isBt: c === BT, isKv: c === KV, isPdf: k === 'pdf' && c !== GT && c !== BT, isNote: k === 'note' && c !== KV, curLabel: c ? this.name(c) : '', status: k === 'pdf' ? (c === GT ? '142' : c === BT ? '23' : '1') + ' / ' + by[c].pages : 'Đã lưu',
      tabs: s.tabs.map(id => ({ label: this.name(id), pdf: this.kind(id) === 'pdf', note: this.kind(id) === 'note', cls: 'z-tab' + (id === c ? ' is-active' : ''), pick: () => this.setState({ cur: id }), close: () => this.close(id) })), closeRight: () => this.setState({ right: false }),
      resume: () => this.setState({ home: false, tabs: s.tabs.includes(GT) ? s.tabs : [GT, ...s.tabs], cur: GT, right: s.order.note.includes(KV) }), onlyA: () => this.say('Bản chạy thử chỉ thêm được file trong project Xác suất', null), goHome: () => this.setState({ home: true, projMenu: false }),
      addPdf: () => this.addPdf(), addNote: () => this.addNote(), draft: s.draft, setDraft: e => this.setState({ draft: e.target.value }), draftKey: e => { if (e.key === 'Enter') this.endEdit(true); if (e.key === 'Escape') this.endEdit(false); }, draftEnd: () => this.endEdit(true),
      menuOn: !!m, menuY: m ? m.y : 0, menuPdf: !!m && this.kind(m.id) === 'pdf', menuNote: !!m && this.kind(m.id) === 'note', closeMenu: () => this.setState({ menu: null }), mUp: () => this.move(m.id, -1), mDown: () => this.move(m.id, 1), mRemove: () => this.remove(m.id), mRename: () => this.setState({ menu: null, edit: m.id, draft: this.name(m.id) }),
      projOn: s.projMenu, openProj: () => this.setState({ projMenu: true }), closeProj: () => this.setState({ projMenu: false }), pa: { on: full, pick: () => this.setState({ proj: 'a', projMenu: false }) }, pb: { on: !full, pick: () => this.setState({ proj: 'b', projMenu: false, omni: false }) },
      omni: s.omni && full, openOmni: () => this.setState({ omni: true, q: '', sel: 0 }), closeOmni: () => this.setState({ omni: false }), q: s.q, setQ: e => this.setState({ q: e.target.value, sel: 0 }), none: this.noHit, hits: hits.map((h, i) => ({ pdf: false, note: false, find: false, add: false, cmd: false, ...h, cls: 'z-row' + (i === sel ? ' is-selected' : ''), over: () => { if (this.state.sel !== i) this.setState({ sel: i }); } })),
      omniKey: e => { const n = hits.length; if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); if (n) this.setState({ sel: (sel + (e.key === 'ArrowDown' ? 1 : n - 1)) % n }); } else if (e.key === 'Enter') { e.preventDefault(); if (hits[sel]) hits[sel].run(); } else if (e.key === 'Escape') this.setState({ omni: false }); },
      toastOn: !!s.toast, toast: s.toast ? s.toast.text : '', canUndo: !!(s.toast && s.toast.undo), undo: () => { const u = this.state.toast.undo; this.setState({ ...u, toast: null }); }, closeToast: () => this.setState({ toast: null }), toggleTheme: () => this.setState({ theme: s.theme === 'light' ? 'dark' : 'light' }),
      dragOn: !!s.drag, gx: s.drag ? s.drag.x : 0, gy: s.drag ? s.drag.y : 0, dragPdf: !!s.drag && this.kind(s.drag.id) === 'pdf', dragNote: !!s.drag && this.kind(s.drag.id) === 'note', dragLabel: s.drag ? this.name(s.drag.id) : '', overMain: s.over };
  }
}'''.replace('__FILES__', json.dumps(pfiles, ensure_ascii=False)).replace('__NEW__', NEW)
PCSS = '.lr{padding:0 2px 0 10px!important}.lhit{display:flex;align-items:center;gap:8px;flex:1;min-width:0;height:100%;padding-right:6px!important}.lr .dots{display:none}.lr:hover .dots,.lr:focus-within .dots,.lr.is-hover .dots{display:inline-grid}.lr:hover .meta,.lr:focus-within .meta,.lr.is-hover .meta{display:none!important}.lname{flex:1;min-width:0;height:24px;margin-left:-6px;padding:0 6px!important;border:0;border-radius:4px;background:var(--bg-surface);box-shadow:inset 0 0 0 2px var(--accent);outline:0!important}.hit{color:var(--accent);font-weight:600}'
write('library/Prototype', 'Bản chạy thử project và mở nhanh', 1440, 900, plib, theme='{{ theme }}', script=PJS, helmet=PCSS, fluid=True)
