# Chạy từ note.py. Bản tương tác: chọn câu, Trích, kéo sang ghi chú, viết lại, bấm nguồn để về đoạn, bấm dấu lề để về ghi chú.
def P(s): return '{{ ' + s + ' }}'
def If(k, b, d='false'): return f'<sc-if value="{P(k)}" hint-placeholder-val="{P(d)}">{b}</sc-if>'
PASS = {
 'defn': ('Với mỗi giá trị <i>y</i> có P(<i>Y</i> = <i>y</i>) &gt; 0, kỳ vọng của <i>X</i> khi biết <i>Y</i> = <i>y</i> là', 'E[X | Y = y] = ∑ x · P(X = x | Y = y), với mỗi giá trị y có P(Y = y) > 0.', '0px'),
 'rv': (RV, 'Kỳ vọng có điều kiện E[X | Y] là một biến ngẫu nhiên, nhận giá trị E[X | Y = y] khi Y = y.', '0px'),
 'thm': (THM, 'Nếu E|X| < ∞ thì E[E[X | Y]] = E[X].', '-60px'),
 'ex': ('Xét kết quả lần tung đầu tiên', 'Xét kết quả lần tung đầu tiên, ta có E[N] = 1 + ½ · E[N], suy ra E[N] = 2.', '0px')}
def passage(k):
    t, _, left = PASS[k]
    bar_ = f'<span class="z-float z-selbar" role="toolbar" aria-label="Thao tác với đoạn chọn"><button class="z-btn ghost" onPointerDown="{P("hold")}" onClick="{P("quoteSel")}">{icon("quote")}Trích<span class="ter" style="font-weight:400;font-size:11px">Ctrl Shift E</span></button><button class="z-btn ghost" onPointerDown="{P("hold")}" onClick="{P("hlSel")}">{icon("highlighter")}Highlight</button></span>'
    tag_ = 'em' if k == 'thm' else 'span'
    return (If(f'p.{k}.marked', f'<button class="n-mark" aria-label="Mở chỗ đã trích trong ghi chú" title="Mở chỗ đã trích trong ghi chú" onClick="{P(f"p.{k}.toNote")}">{icon("quote",14)}</button>')
        + If(f'p.{k}.bar', f'<span class="n-at"><span class="n-ui" style="position:absolute;z-index:6;bottom:22px;left:{left}">{bar_}</span></span>')
        + f'<{tag_} class="{P(f"p.{k}.cls")}" data-p="{k}" role="button" tabindex="0" onPointerDown="{P(f"p.{k}.down")}" onKeyDown="{P(f"p.{k}.key")}">{t}</{tag_}>')
mk = {'defn': 'Cho hai biến ngẫu nhiên rời rạc <i>X</i> và <i>Y</i>. ' + passage('defn'), 'rv': passage('rv'), 'thm': '<strong>Định lý 4.5</strong> (Kỳ vọng toàn phần). ' + passage('thm'), 'ex': passage('ex') + ', ta có'}
paper_ = paper_expectation(marks=mk).replace('zoom:1"', f'zoom:{P("zoom")}"').replace('data-paper="original"', f'data-paper="{P("paper")}"')
well_ = f'<div ref="{P("wellRef")}" style="position:absolute;inset:0;overflow:auto;background:var(--bg-sunken)" onPointerDown="{P("clear")}"><div style="display:flex;justify-content:center;padding:12px 0">{paper_}</div></div>'
blocks_ = (f'<sc-for list="{P("blocks")}" as="b" hint-placeholder-count="6"><div data-b="{P("b.id")}">'
    + If('b.isH1', f'<h1>{P("b.text")}</h1>') + If('b.isH2', f'<h2>{P("b.text")}</h2>')
    + If('b.isQ', f'<blockquote class="{P("b.cls")}">{P("b.text")} <button class="z-chip" onClick="{P("b.toPdf")}">{icon("file-text",12)}{SRC}</button></blockquote>')
    + If('b.isP', f'<textarea class="n-ta" rows="1" aria-label="Đoạn ghi chú" placeholder="{P("b.ph")}" value="{P("b.text")}" ref="{P("b.fit")}" onChange="{P("b.edit")}" onFocus="{P("b.focus")}" onKeyDown="{P("b.key")}"></textarea>')
    + If('b.isT', f'<button class="n-task" style="width:100%" role="checkbox" aria-checked="{P("b.on")}" onClick="{P("b.toggle")}"><span class="{P("b.ck")}">{If("b.on", icon("check",12))}</span><span class="{P("b.tc")}">{P("b.text")}</span></button>')
    + '</div></sc-for>')
note_ = (f'<div style="position:absolute;inset:0;overflow:auto" ref="{P("noteRef")}"><div class="z-note" ref="{P("colRef")}" style="position:relative">{blocks_}'
    + If('ins', f'<div style="position:absolute;left:32px;right:32px;top:{P("insY")}px;pointer-events:none"><div class="n-ins" style="margin:0"><span>{icon("quote",12)}Trích vào ghi chú</span></div></div>') + '</div></div>')
def stab(n, k): return f'<div class="z-tabs"><div class="z-tab is-active">{kind_icon(k,14)}<span class="ell" style="padding-right:6px">{n}</span></div></div>'
bar_t = (f'<header class="z-title"><div style="display:flex;align-items:center;gap:6px;font-weight:600;padding-left:8px">{icon("library",16,style="color:var(--accent)")}Xác suất</div><span></span>'
    f'<div class="right" style="padding-right:8px"><button class="z-btn ghost" onClick="{P("reset")}">{icon("rotate-ccw",14)}Làm lại từ đầu</button><button class="z-ibtn" aria-label="Đổi theme sáng hoặc tối" onClick="{P("toggleTheme")}">{icon("moon")}</button></div></header>')
body_ = (f'<div class="z-win" ref="{P("rootRef")}" style="height:100vh;user-select:none;cursor:{P("cursor")}">{bar_t}<div class="z-body"><main class="z-panes">'
    f'<section class="{P("pdfCls")}" style="flex:55 1 0px;overflow:hidden">{stab(GT,"pdf")}<div class="z-content">{well_}</div><div class="z-status"><span>142 / 420</span><span style="padding-right:6px">Chọn một câu trong trang, rồi kéo sang ghi chú</span></div></section>{divider()}'
    f'<section class="{P("noteCls")}" style="flex:45 1 0px;overflow:hidden">{stab(KV,"note")}<div class="z-content" ref="{P("dropRef")}">{note_}</div><div class="z-status"><span>{P("saved")}</span><span style="padding-right:6px">{P("words")} từ</span></div></section></main></div>'
    + If('dragging', f'<div class="z-ghost" style="left:{P("gx")}px;top:{P("gy")}px;max-width:256px;pointer-events:none;opacity:{P("go")}">{icon("quote",16,"k-pdf")}<span class="ell">{P("gt")}</span><span class="ter t-small">tr. 142</span></div>') + '</div>')
PCSS = CSS + '''
.z .n-ta{display:block;width:100%;margin:0 0 12px;padding:0;border:0;background:none;resize:none;overflow:hidden;font:400 16px/26px var(--font-ui);color:var(--text-primary);caret-color:var(--accent);user-select:text}
.z .n-ta:focus-visible{outline:0}
.z [data-p]{cursor:pointer;border-radius:2px;touch-action:none} .z [data-p]:hover:not(.sel):not(.hl){background:var(--bg-hover)}
.z .n-fl{animation:n-fl 1200ms linear} @keyframes n-fl{0%,58%{background-color:var(--accent-soft);box-shadow:0 0 0 3px var(--accent)}100%{box-shadow:0 0 0 3px transparent}}
.z button.n-task{cursor:default}
'''
JS = '''const PASS = __PASS__;
const START = () => [
  { id: 'a', type: 'h1', text: 'Kỳ vọng có điều kiện' }, { id: 'b', type: 'p', text: 'Ý chính: biết thêm Y thì mình đoán X sát hơn.' },
  { id: 'c', type: 'q', src: 'rv', text: PASS.rv }, { id: 'd', type: 'p', text: 'Khi biết Y thì mình tính trung bình X trong nhóm đó. Y chưa biết trước nên kết quả cũng thay đổi theo Y.' },
  { id: 'e', type: 'h2', text: 'Kỳ vọng toàn phần' }, { id: 'f', type: 'p', text: 'Muốn tính trung bình chung thì chia theo nhóm trước.' },
  { id: 'g', type: 'h2', text: 'Còn phải làm' }, { id: 'h', type: 't', text: 'Đọc lại ví dụ 4.6', on: true }, { id: 'i', type: 't', text: 'Làm bài 5.1 và 5.2', on: false }];
class Component extends DCLogic {
  state = { theme: 'light', blocks: START(), caret: 'f', sel: null, hl: { rv: true }, drag: null, at: null, flash: null, saved: 'Đã lưu', zoom: 1, focus: 'pdf', n: 0 };
  want = null;
  componentDidMount() {
    this.measure = () => { if (!this.well) return; const z = Math.max(.5, Math.min(1.25, (this.well.offsetWidth - 28) / 612)); if (Math.abs(z - this.state.zoom) > .005) this.setState({ zoom: z }); };
    this.ro = new ResizeObserver(this.measure); if (this.well) this.ro.observe(this.well); this.measure();
    this.onKey = e => { if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key.toLowerCase() === 'e' && this.state.sel) { e.preventDefault(); this.quoteSel(); } else if (e.key === 'Escape' && !this.state.drag) this.setState({ sel: null }); };
    window.addEventListener('keydown', this.onKey);
  }
  componentWillUnmount() { this.ro.disconnect(); this.stop && this.stop(); window.removeEventListener('keydown', this.onKey); clearTimeout(this.t1); clearTimeout(this.t2); }
  pt(e, el) { const r = el.getBoundingClientRect(), k = r.width / el.offsetWidth || 1; return { x: (e.clientX - r.left) / k, y: (e.clientY - r.top) / k, w: el.offsetWidth, h: el.offsetHeight }; }
  dirty() { clearTimeout(this.t2); this.t2 = setTimeout(() => this.setState({ saved: 'Đã lưu' }), 600); return 'Đang lưu…'; }
  // Trích: thêm khối trích dẫn và một dòng trống có con trỏ.
  insert(id, i) {
    const n = this.state.n + 1, q = { id: 'q' + n, type: 'q', src: id, text: PASS[id] }, w = { id: 'w' + n, type: 'p', text: '', invite: true };
    const b = this.state.blocks.slice(); b.splice(i, 0, q, w); this.want = w.id;
    this.setState({ blocks: b, n, sel: null, caret: w.id, focus: 'note', saved: this.dirty() });
  }
  quoteSel = () => { const s = this.state, i = s.blocks.findIndex(b => b.id === s.caret); this.insert(s.sel, i < 0 ? s.blocks.length : i + 1); };
  // Khe chèn gần con trỏ nhất. Không chèn trước tiêu đề.
  gapAt(e) {
    const d = this.pt(e, this.drop); if (d.x < 0 || d.x > d.w || d.y < 0 || d.y > d.h) return null;
    const y = this.pt(e, this.col).y, els = [...this.col.querySelectorAll('[data-b]')], gaps = [];
    els.forEach((el, i) => { const end = el.offsetTop + el.offsetHeight, next = els[i + 1]; gaps.push({ i: i + 1, y: next ? (end + next.offsetTop) / 2 - 4 : end + 2 }); });
    return gaps.reduce((a, b) => Math.abs(b.y - y) < Math.abs(a.y - y) ? b : a);
  }
  startDrag(e, id) {
    if (e.button) return; e.stopPropagation(); this.stop && this.stop();
    const sx = e.clientX, sy = e.clientY; let moved = false;
    const move = ev => { if (!moved && Math.hypot(ev.clientX - sx, ev.clientY - sy) < 4) return; moved = true; const r = this.pt(ev, this.root); this.setState({ sel: id, drag: { x: Math.min(r.x + 10, r.w - 264), y: r.y + 8 }, at: this.gapAt(ev) }); };
    const up = ev => { this.stop(); const g = moved && ev.type === 'pointerup' ? this.gapAt(ev) : null; this.setState({ drag: null, at: null }); if (g) this.insert(id, g.i); else if (!moved) this.setState({ sel: id, focus: 'pdf' }); };
    const key = ev => { if (ev.key === 'Escape') { ev.preventDefault(); this.stop(); this.setState({ drag: null, at: null }); } };
    window.addEventListener('pointermove', move); window.addEventListener('pointerup', up); window.addEventListener('pointercancel', up); window.addEventListener('keydown', key, true);
    this.stop = () => { window.removeEventListener('pointermove', move); window.removeEventListener('pointerup', up); window.removeEventListener('pointercancel', up); window.removeEventListener('keydown', key, true); this.stop = null; };
  }
  jump(kind, id) {
    clearTimeout(this.t1); this.setState({ flash: null, sel: null, focus: kind });
    requestAnimationFrame(() => {
      const box = kind === 'pdf' ? this.well : this.note, el = kind === 'pdf' ? box.querySelector('[data-p="' + id + '"]') : box.querySelector('[data-b="' + (this.state.blocks.find(b => b.src === id) || {}).id + '"]');
      if (el) { const a = el.getBoundingClientRect(), c = box.getBoundingClientRect(), k = c.height / box.offsetHeight || 1; if (a.top < c.top || a.bottom > c.bottom) box.scrollTop += (a.top - c.top) / k - box.offsetHeight / 3; }
      this.setState({ flash: { kind, id } }); this.t1 = setTimeout(() => this.setState({ flash: null }), 1200);
    });
  }
  edit(id, patch) { this.setState({ blocks: this.state.blocks.map(b => b.id === id ? { ...b, ...patch } : b), saved: this.dirty() }); }
  renderVals() {
    const s = this.state, fl = (k, id) => s.flash && s.flash.kind === k && s.flash.id === id, first = {};
    s.blocks.forEach(b => { if (b.src && !first[b.src]) first[b.src] = b.id; });
    const p = {}; for (const id in PASS) p[id] = { marked: !!first[id], bar: s.sel === id && !s.drag, cls: s.sel === id ? 'sel' : (s.hl[id] ? 'hl' : '') + (fl('pdf', id) ? ' n-fl' : ''),
      down: e => this.startDrag(e, id), key: e => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); this.setState({ sel: id }); } }, toNote: () => this.jump('note', id) };
    const blocks = s.blocks.map(b => ({ ...b, isH1: b.type === 'h1', isH2: b.type === 'h2', isQ: b.type === 'q', isP: b.type === 'p', isT: b.type === 't', ph: b.invite ? 'Viết lại bằng lời của bạn' : '', cls: fl('note', b.src) && first[b.src] === b.id ? 'n-fl' : '', toPdf: () => this.jump('pdf', b.src),
      fit: el => { if (!el) return; el.style.height = 'auto'; el.style.height = el.scrollHeight + 'px'; if (this.want === b.id) { this.want = null; el.focus({ preventScroll: true }); } },
      edit: e => this.edit(b.id, { text: e.target.value }), focus: () => { if (s.caret !== b.id || s.focus !== 'note') this.setState({ caret: b.id, focus: 'note' }); },
      key: e => { if (e.key === 'Backspace' && !b.text && b.invite) { e.preventDefault(); this.setState({ blocks: s.blocks.filter(x => x.id !== b.id), saved: this.dirty() }); } },
      toggle: () => this.edit(b.id, { on: !b.on }), ck: 'z-check' + (b.on ? ' is-on' : ''), tc: b.on ? 'sec' : '' }));
    return { p, blocks, theme: s.theme, paper: s.theme === 'dark' ? 'dark' : 'original', zoom: s.zoom, saved: s.saved, words: s.blocks.reduce((n, b) => n + b.text.split(/\\s+/).filter(Boolean).length, 0),
      wellRef: this.r1 ||= el => { this.well = el; if (el && this.ro) this.ro.observe(el); }, noteRef: this.r2 ||= el => { this.note = el; }, colRef: this.r3 ||= el => { this.col = el; }, dropRef: this.r4 ||= el => { this.drop = el; }, rootRef: this.r5 ||= el => { this.root = el; },
      ins: !!s.at, insY: s.at ? s.at.y : 0, dragging: !!s.drag, gx: s.drag ? s.drag.x : 0, gy: s.drag ? s.drag.y : 0, go: s.drag ? 1 : 0, gt: s.sel ? PASS[s.sel] : '', cursor: s.drag ? 'grabbing' : 'default',
      pdfCls: 'z-pane' + (s.focus === 'pdf' ? ' is-focused' : ''), noteCls: 'z-pane' + (s.focus === 'note' ? ' is-focused' : ''), hold: e => e.stopPropagation(), quoteSel: this.quoteSel, hlSel: () => this.setState({ hl: { ...s.hl, [s.sel]: !s.hl[s.sel] }, sel: null }), clear: () => { if (s.sel) this.setState({ sel: null }); },
      reset: () => this.setState({ blocks: START(), caret: 'f', sel: null, hl: { rv: true }, flash: null, saved: 'Đã lưu' }), toggleTheme: () => this.setState({ theme: s.theme === 'light' ? 'dark' : 'light' }) };
  }
}'''.replace('__PASS__', json.dumps({k: v[1] for k, v in PASS.items()}, ensure_ascii=False))
write('note/Prototype', 'Bản chạy thử trích dẫn', 1440, 900, body_, theme='{{ theme }}', script=JS, helmet=PCSS, fluid=True)
