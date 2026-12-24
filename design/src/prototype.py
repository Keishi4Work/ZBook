# Chạy từ frame.py. Bản tương tác của khung: tab, xem trước, 2 pane, kéo thả, thanh chia, mở nhanh, theme.
def P(s): return '{{ ' + s + ' }}'
files = [{'id': p[0], 'kind': 'pdf', 'meta': pdf_meta(p), 'pages': p[1]} for p in PDFS] + [{'id': n, 'kind': 'note', 'meta': '', 'pages': 0} for n in NOTES]
KI = f'<sc-if value="{P("f.isPdf")}" hint-placeholder-val="{P("true")}">{kind_icon("pdf")}</sc-if><sc-if value="{P("f.isNote")}" hint-placeholder-val="{P("false")}">{kind_icon("note")}</sc-if>'
KT = KI.replace('f.is', 't.is').replace('width="16" height="16"', 'width="14" height="14"')
def rows(list_): return f'<sc-for list="{P(list_)}" as="f" hint-placeholder-count="5"><button class="{P("f.cls")}" onPointerDown="{P("f.down")}" onClick="{P("f.open")}" onDoubleClick="{P("f.pin")}">{KI}<span class="name ell">{P("f.id")}</span><span class="meta">{P("f.meta")}</span></button></sc-for>'
def g(label, n, l): return f'<div><div class="z-group">{icon("chevron-down",14)}<span>{label}</span><span class="n num">{n}</span></div><div style="display:flex;flex-direction:column;gap:1px;padding:0 6px">{rows(l)}</div></div>'
side_ = (f'<nav class="z-side" aria-label="Tài liệu trong project" style="width:{P("sideW")}px;overflow:hidden;transition:width 200ms cubic-bezier(.4,0,.2,1);border-right-width:{P("sideB")}px"><div style="width:256px;height:100%;display:flex;flex-direction:column">'
         f'<div style="padding:14px 14px 12px;display:flex;flex-direction:column;gap:6px"><div style="display:flex;justify-content:space-between" class="t-small ter num"><span>Đã đọc {vn(READ)}/{vn(TOTAL)} trang</span><span>19%</span></div>{progress(READ*100/TOTAL)}</div>'
         f'<div style="flex:1;display:flex;flex-direction:column;gap:12px">{g("PDF", 6, "pdfs")}{g("Ghi chú", 4, "notes")}</div>'
         f'<div class="foot"><span style="flex:1">Alt bấm: mở bên cạnh</span><button class="z-ibtn sm" aria-label="Đổi theme sáng hoặc tối" onClick="{P("toggleTheme")}">{icon("moon",14)}</button></div></div></nav>')
fit = lambda s: s.replace('zoom:1"', f'zoom:{P("p.zoom")}"').replace('data-paper="original"', f'data-paper="{P("paper")}"')
generic = f'<article class="z-paper" data-paper="{P("paper")}" style="zoom:{P("p.zoom")}"><h2>{P("p.active")}</h2><p>Bản chạy thử chỉ có nội dung mẫu cho Giáo trình Xác suất, Bài tập có lời giải và ghi chú Kỳ vọng có điều kiện.</p></article>'
def when(k, b, d='false'): return f'<sc-if value="{P("p."+k)}" hint-placeholder-val="{P(d)}">{b}</sc-if>'
def wl(b): return f'<div style="position:absolute;inset:0;overflow:auto;background:var(--bg-sunken)"><div style="display:flex;justify-content:center;padding:12px 0">{b}</div></div>'
content = (when('isText', wl(fit(paper_expectation(quoted=False))), 'true') + when('isEx', wl(fit(paper_exercise()))) + when('isOtherPdf', wl(generic))
           + when('isKv', f'<div style="position:absolute;inset:0;overflow:auto">{note_expectation(caret=False)}</div>')
           + when('isOtherNote', f'<div class="z-note"><h1>{P("p.active")}</h1><p class="hint">Ghi chú mẫu, chưa có nội dung.</p></div>'))
tabs_ = (f'<sc-for list="{P("p.tabs")}" as="t" hint-placeholder-count="1"><div class="{P("t.cls")}" onPointerDown="{P("t.down")}"><button style="display:flex;align-items:center;gap:6px;min-width:0;height:100%" onClick="{P("t.pick")}" onDoubleClick="{P("t.pin")}">{KT}<span class="ell">{P("t.id")}</span></button>'
         f'<button class="z-ibtn sm x" aria-label="Đóng tab" onClick="{P("t.close")}">{icon("x",12)}</button></div></sc-for>')
stat = (f'<div class="z-status">{when("isPdf", f"<span>{P(chr(112)+chr(46)+chr(112)+chr(97)+chr(103)+chr(101))}</span><span style={chr(34)}padding-right:6px{chr(34)}>Vừa bề rộng · {P(chr(112)+chr(46)+chr(112)+chr(99)+chr(116))}%</span>", "true")}{when("isNote", "<span>Đã lưu</span>")}</div>')
panes_ = (f'<sc-for list="{P("panes")}" as="p" hint-placeholder-count="1"><sc-if value="{P("p.second")}" hint-placeholder-val="{P("false")}"><div class="{P("divCls")}" onPointerDown="{P("divDown")}" onDoubleClick="{P("divReset")}"></div></sc-if>'
          f'<section class="{P("p.cls")}" style="flex:{P("p.flex")} 1 0px;overflow:hidden;transition:{P("flexT")}" onPointerDown="{P("p.focus")}"><div class="z-tabs">{tabs_}</div><div class="z-content">{content}</div>{stat}</section></sc-for>')
omni_ = (f'<button class="z-field quiet" style="height:26px;justify-content:center;font-size:12px" onClick="{P("openOmni")}">{icon("search",14)}<span>Mở file</span></button>')
bar = (f'<header class="z-title"><div style="display:flex;align-items:center;gap:6px;font-weight:600;padding-left:8px">{icon("library",16,style="color:var(--accent)")}Xác suất</div>{omni_}'
       f'<div class="right" style="padding-right:8px"><button class="{P("sideCls")}" aria-label="Ẩn hoặc hiện sidebar" onClick="{P("toggleSide")}">{icon("panel-left")}</button><button class="{P("splitCls")}" aria-label="Chia hai pane" onClick="{P("toggleSplit")}">{icon("columns-2")}</button></div></header>')
omniBox = (f'<sc-if value="{P("omni")}" hint-placeholder-val="{P("false")}"><button aria-label="Đóng bảng mở nhanh" onClick="{P("closeOmni")}" style="position:absolute;inset:36px 0 0 0;z-index:7;width:100%"></button><div class="z-float" style="position:absolute;z-index:8;top:42px;left:50%;width:480px;max-width:calc(100% - 32px);transform:translateX(-50%);padding:8px;display:flex;flex-direction:column;gap:6px">'
           f'<label class="z-field">{icon("search")}<input aria-label="Tên file" placeholder="Gõ tên file, không cần dấu" ref="{P("omniRef")}" value="{P("q")}" onChange="{P("setQ")}" onKeyDown="{P("omniKey")}"></label><div style="display:flex;flex-direction:column">{rows("found").replace(P("f.open"), P("f.go"))}</div><sc-if value="{P("none")}" hint-placeholder-val="{P("false")}"><span class="ter" style="padding:4px 10px">Không có file nào khớp</span></sc-if></div></sc-if>')
GH = (f'<sc-if value="{P("dragging")}" hint-placeholder-val="{P("false")}"><div class="z-ghost" style="left:{P("gx")}px;top:{P("gy")}px;pointer-events:none"><sc-if value="{P("dragPdf")}" hint-placeholder-val="{P("false")}">{kind_icon("pdf")}</sc-if><sc-if value="{P("dragNote")}" hint-placeholder-val="{P("false")}">{kind_icon("note")}</sc-if>{P("dragName")}</div></sc-if>'
      f'<sc-if value="{P("zoneOn")}" hint-placeholder-val="{P("false")}"><div style="position:absolute;top:34px;bottom:26px;left:0;right:0;pointer-events:none;z-index:5"><div style="position:absolute;top:0;bottom:0;left:{P("zl")}%;width:{P("zw")}%;transition:left 120ms cubic-bezier(0,0,.2,1),width 120ms cubic-bezier(0,0,.2,1)"><div class="z-drop" style="inset:0"><span>{P("zoneLabel")}</span></div></div></div></sc-if>')
gh1, gh2 = GH[:GH.index('<sc-if value="{{ zoneOn')], GH[GH.index('<sc-if value="{{ zoneOn'):]
proto = f'<div class="z-win" ref="{P("rootRef")}" style="height:100vh;user-select:none">{bar}<div class="z-body">{side_}<main class="z-panes" ref="{P("mainRef")}">{panes_}{gh2}</main></div>{omniBox}{gh1}</div>'
JS = '''const FILES = __FILES__;
const by = Object.fromEntries(FILES.map(f => [f.id, f]));
const plain = s => s.normalize('NFD').replace(/[\\u0300-\\u036f]/g, '').replace(/đ/g, 'd').replace(/Đ/g, 'D').toLowerCase();
class Component extends DCLogic {
  state = { theme: 'light', side: true, panes: [{ tabs: [{ id: 'Giáo trình Xác suất' }], active: 'Giáo trình Xác suất' }], focus: 0, split: 50, drag: null, zone: null, div: false, anim: null, omni: false, q: '', w: 1184 };
  root = null; main = null; dragged = false;
  componentDidMount() {
    this.measure = () => { if (this.main) { const w = this.main.offsetWidth; if (Math.abs(w - this.state.w) > 1) this.setState({ w }); } };
    this.ro = new ResizeObserver(this.measure); if (this.main) this.ro.observe(this.main);
  }
  componentWillUnmount() { this.ro.disconnect(); this.stop && this.stop(); clearTimeout(this.timer); }
  pt(e, el) { const r = el.getBoundingClientRect(), k = r.width / el.offsetWidth || 1; return { x: (e.clientX - r.left) / k, y: (e.clientY - r.top) / k, w: el.offsetWidth, h: el.offsetHeight }; }
  track(move, up) {
    this.stop && this.stop();
    const key = e => { if (e.key === 'Escape') { e.preventDefault(); e.stopImmediatePropagation(); this.stop(); up(null); } }, end = e => { this.stop(); up(e); };
    window.addEventListener('pointermove', move); window.addEventListener('pointerup', end); window.addEventListener('pointercancel', end); window.addEventListener('keydown', key, true);
    this.stop = () => { window.removeEventListener('pointermove', move); window.removeEventListener('pointerup', end); window.removeEventListener('pointercancel', end); window.removeEventListener('keydown', key, true); this.stop = null; };
  }
  // Mở file: pane đang focus, thay tab xem trước cũ. keep = tab giữ lại.
  put(panes, id, i, keep) {
    return panes.map((p, k) => { if (k !== i) return p;
      const has = p.tabs.find(t => t.id === id);
      const tabs = has ? p.tabs.map(t => t.id === id && keep ? { id } : t) : keep ? [...p.tabs, { id }] : [...p.tabs.filter(t => !t.preview), { id, preview: true }];
      return { tabs, active: id }; });
  }
  open(id, keep) {
    const s = this.state, at = by[id].kind === 'note' ? s.panes.findIndex(p => p.tabs.some(t => t.id === id)) : -1, i = at < 0 ? s.focus : at; // cùng PDF được mở ở cả hai pane, cùng ghi chú thì chuyển tới chỗ đang mở
    this.setState({ panes: this.put(s.panes, id, i, keep), focus: i, omni: false, q: '' });
  }
  openBeside(id) { const s = this.state; if (by[id].kind === 'note' && s.panes.some(p => p.tabs.some(t => t.id === id))) { this.open(id, true); return; } if (s.panes.length === 2) this.setState({ panes: this.put(s.panes, id, 1 - s.focus, true), focus: 1 - s.focus }); else this.splitWith(id, 'right', s.panes); }
  splitWith(id, where, panes) {
    const np = { tabs: [{ id }], active: id }, first = where === 'left', next = first ? [np, ...panes] : [...panes, np];
    // Hai pane không đủ 360 px mỗi bên thì ẩn sidebar trước.
    const total = this.main.offsetWidth, side = this.state.side && total >= 721;
    const kinds = next.map(p => by[p.active].kind), split = kinds[0] === kinds[1] ? 50 : kinds[0] === 'pdf' ? 55 : 45;
    this.setState({ panes: next, focus: first ? 0 : 1, split, side, anim: first ? 'inL' : 'inR', omni: false });
    requestAnimationFrame(() => requestAnimationFrame(() => this.setState({ anim: 'run' }))); clearTimeout(this.timer); this.timer = setTimeout(() => this.setState({ anim: null }), 260);
  }
  closePane(i, panes) {
    this.setState({ anim: i ? 'inR' : 'inL', closing: true }); clearTimeout(this.timer);
    this.timer = setTimeout(() => this.setState({ panes: [panes[1 - i]], focus: 0, anim: null, closing: false }), 200);
  }
  without(p, id) { const tabs = p.tabs.filter(t => t.id !== id), at = p.tabs.findIndex(t => t.id === id); return { tabs, active: p.active === id ? (tabs[Math.min(at, tabs.length - 1)] || {}).id : p.active }; }
  closeTab(i, id) {
    const s = this.state, next = this.without(s.panes[i], id);
    if (!next.tabs.length) { if (s.panes.length === 2) this.closePane(i, s.panes); return; }
    this.setState({ panes: s.panes.map((p, k) => k === i ? next : p) });
  }
  zoneAt(e) {
    const m = this.pt(e, this.main); if (m.x < 0 || m.x > m.w || m.y < 0 || m.y > m.h) return null;
    const f = m.x * 100 / m.w; if (this.state.panes.length === 2) return f < this.state.split ? 'p0' : 'p1';
    return f < 25 ? 'left' : f > 75 ? 'right' : 'p0';
  }
  startDrag(e, id, from) {
    if (e.button || e.altKey) return; const sx = e.clientX, sy = e.clientY; this.dragged = false;
    this.track(ev => {
      if (!this.dragged && Math.hypot(ev.clientX - sx, ev.clientY - sy) < 4) return;
      this.dragged = true; const r = this.pt(ev, this.root); this.setState({ drag: { id, x: Math.min(r.x + 10, r.w - 220), y: r.y + 8 }, zone: this.zoneAt(ev) });
    }, ev => { const z = this.dragged && ev ? this.zoneAt(ev) : null; this.setState({ drag: null, zone: null }); if (z) this.drop(id, from, z); setTimeout(() => { this.dragged = false; }, 0); });
  }
  drop(id, from, z) {
    const s = this.state; let panes = s.panes;
    if (z === 'left' || z === 'right') {
      if (from !== null && panes[0].tabs.length > 1) panes = [this.without(panes[0], id)]; else if (by[id].kind === 'note' && panes[0].tabs.some(t => t.id === id)) return;
      this.splitWith(id, z, panes); return;
    }
    const to = +z[1]; if (from === null && by[id].kind === 'note') { const at = panes.findIndex(p => p.tabs.some(t => t.id === id)); if (at >= 0) from = at; } if (from === to) { this.setState({ panes: this.put(panes, id, to, true), focus: to }); return; }
    panes = this.put(panes, id, to, true);
    if (from !== null) { const left = this.without(panes[from], id); if (!left.tabs.length) { this.closePane(from, panes); return; } panes = panes.map((p, k) => k === from ? left : p); }
    this.setState({ panes, focus: to });
  }
  renderVals() {
    const s = this.state, two = s.panes.length === 2, cur = s.panes[s.focus] || s.panes[0];
    const file = f => ({ ...f, isPdf: f.kind === 'pdf', isNote: f.kind === 'note', cls: 'z-row' + (f.id === cur.active ? ' is-selected' : s.panes.some(p => p.active === f.id) ? ' is-open' : '') + (s.drag && s.drag.id === f.id ? ' is-dragging' : ''),
      down: e => this.startDrag(e, f.id, null), open: e => { if (this.dragged) return; e.altKey ? this.openBeside(f.id) : this.open(f.id, false); }, pin: () => this.open(f.id, true), go: () => { if (!this.dragged) this.open(f.id, true); } });
    const found = FILES.filter(f => plain(f.id).includes(plain(s.q))).map(file);
    const share = i => !two ? 100 : s.anim === 'inR' ? (i ? 0.01 : 100) : s.anim === 'inL' ? (i ? 100 : 0.01) : i ? 100 - s.split : s.split;
    const panes = s.panes.map((p, i) => { const f = by[p.active], pw = two ? s.w * share(i) / 100 : s.w, end = two ? s.w * (i ? 100 - s.split : s.split) / 100 : s.w, zoom = Math.max(.4, Math.min(1.25, ((s.anim ? end : pw) - 28) / 612));
      return { active: p.active, second: i === 1, flex: share(i), cls: 'z-pane' + (i === s.focus ? ' is-focused' : ''), zoom, pct: Math.round(zoom * 100), page: '142 / ' + f.pages, ...(f.id !== 'Giáo trình Xác suất' ? { page: '1 / ' + f.pages } : {}), ...(f.id === 'Bài tập có lời giải' ? { page: '23 / 156' } : {}),
        isPdf: f.kind === 'pdf', isNote: f.kind === 'note', isText: f.id === 'Giáo trình Xác suất', isEx: f.id === 'Bài tập có lời giải', isKv: f.id === 'Kỳ vọng có điều kiện',
        isOtherPdf: f.kind === 'pdf' && !['Giáo trình Xác suất', 'Bài tập có lời giải'].includes(f.id), isOtherNote: f.kind === 'note' && f.id !== 'Kỳ vọng có điều kiện',
        focus: () => { if (this.state.focus !== i) this.setState({ focus: i }); },
        tabs: p.tabs.map(t => ({ id: t.id, isPdf: by[t.id].kind === 'pdf', isNote: by[t.id].kind === 'note', cls: 'z-tab' + (t.id === p.active ? ' is-active' : '') + (t.preview ? ' is-preview' : ''), down: e => this.startDrag(e, t.id, i),
          pick: () => { if (!this.dragged) this.setState({ focus: i, panes: this.state.panes.map((q, k) => k === i ? { ...q, active: t.id } : q) }); }, pin: () => this.setState({ panes: this.put(this.state.panes, t.id, i, true) }), close: e => { e.stopPropagation(); if (!this.dragged) this.closeTab(i, t.id); } })) }; });
    const Z = { left: [0, 50, 'Mở bên trái'], right: [50, 50, 'Mở bên phải'], p0: [0, two ? s.split : 100, 'Mở tại đây'], p1: [s.split, 100 - s.split, 'Mở tại đây'] }[s.zone] || [0, 100, ''];
    return { theme: s.theme, paper: s.theme === 'dark' ? 'dark' : 'original', rootRef: this.rootRef ||= el => { this.root = el; }, mainRef: this.mainRef ||= el => { this.main = el; if (el && this.ro) this.ro.observe(el); }, omniRef: this.omniRef ||= el => { if (el) el.focus(); },
      pdfs: FILES.filter(f => f.kind === 'pdf').map(file), notes: FILES.filter(f => f.kind === 'note').map(file), found, none: !found.length, panes,
      sideW: s.side ? 256 : 0, sideB: s.side ? 1 : 0, sideCls: 'z-ibtn' + (s.side ? ' is-on' : ''), splitCls: 'z-ibtn' + (two ? ' is-on' : ''),
      flexT: s.anim === 'run' || s.closing ? 'flex-grow 200ms cubic-bezier(.4,0,.2,1)' : 'none',
      toggleTheme: () => this.setState({ theme: s.theme === 'light' ? 'dark' : 'light' }), toggleSide: () => this.setState({ side: !s.side }),
      toggleSplit: () => { if (two) this.closePane(1 - s.focus, s.panes); else this.splitWith(cur.active === 'Kỳ vọng có điều kiện' ? 'Giáo trình Xác suất' : 'Kỳ vọng có điều kiện', 'right', s.panes); },
      divCls: 'z-divider' + (s.div ? ' is-hover' : ''), divReset: () => { const k = s.panes.map(p => by[p.active].kind); this.setState({ split: k[0] === k[1] ? 50 : k[0] === 'pdf' ? 55 : 45 }); },
      divDown: e => { e.preventDefault(); this.setState({ div: true }); this.track(ev => { const m = this.pt(ev, this.main), min = Math.min(50, 36000 / m.w); this.setState({ split: Math.max(min, Math.min(100 - min, m.x * 100 / m.w)) }); }, () => this.setState({ div: false })); },
      omni: s.omni, q: s.q, openOmni: () => this.setState({ omni: true, q: '' }), closeOmni: () => this.setState({ omni: false }), setQ: e => this.setState({ q: e.target.value }),
      omniKey: e => { if (e.key === 'Escape') this.setState({ omni: false }); if (e.key === 'Enter' && found[0]) this.open(found[0].id, true); },
      dragging: !!s.drag, gx: s.drag ? s.drag.x : 0, gy: s.drag ? s.drag.y : 0, dragName: s.drag ? s.drag.id : '', dragPdf: !!s.drag && by[s.drag.id].kind === 'pdf', dragNote: !!s.drag && by[s.drag.id].kind === 'note', zoneOn: !!s.zone, zl: Z[0], zw: Z[1], zoneLabel: Z[2] };
  }
}'''.replace('__FILES__', json.dumps(files, ensure_ascii=False))
write('frame/Prototype', 'Bản chạy thử khung ứng dụng', 1440, 900, proto, theme='{{ theme }}', script=JS, fluid=True)
