"""Màu và kích thước cho code: đọc `zbook.css`, đo tương phản, ghi `tokens.json`.

Chạy `python3 design/tokens.py`, rồi `cargo run -p xtask -- gen-theme`.
"""
import json, os, re

ROOT = os.path.dirname(os.path.abspath(__file__))
css = open(os.path.join(ROOT, 'zbook.css'), encoding='utf-8').read()
def toks(sel): return dict(re.findall(r'--([\w-]+):([^;]+);', re.search(re.escape(sel) + r'\{(.*?)\n\}', css, re.S).group(1)))
L = toks('.z'); THEMES = {'light': L, **{t: {**L, **toks(f'.z[data-theme="{t}"]')} for t in ('dark', 'mono', 'mono-dark', 'wood')}}; D = THEMES['dark']
pd = re.search(r'data-paper="dark"\]\{(.*?)\}', css).group(1); PD = dict(x.split(':') for x in pd.replace('--','').split(';'))
def lum(h):
    c = [int(h[i:i+2], 16)/255 for i in (1, 3, 5)]; c = [x/12.92 if x <= .03928 else ((x+.055)/1.055)**2.4 for x in c]
    return .2126*c[0] + .7152*c[1] + .0722*c[2]
def cr(a, b): a, b = sorted((lum(a), lum(b)), reverse=True); return (a+.05)/(b+.05)


if __name__ == '__main__':
    bad = [(t, k, b, round(cr(d[k], d[b]), 2)) for t, d in THEMES.items() for k in ['text-primary','text-secondary','text-tertiary','accent','kind-pdf','kind-note','success','warning','danger'] for b in ['bg-chrome','bg-surface','bg-sunken','bg-raised','bg-selected'][:5 if k[:5] == 'text-' and k != 'text-tertiary' else 4] if cr(d[k], d[b]) < 4.5]
    print('Cặp dưới 4,5:1:', bad or 'không có', '| chữ phụ trên nền chọn', *(round(cr(d['text-secondary'], d['bg-selected']), 2) for d in THEMES.values()), '| nút chính', *(round(cr(d['accent'], d['accent-on']), 2) for d in THEMES.values()))

    # --- token cho code
    norm = lambda d: {k: v.strip() for k, v in d.items() if v.strip().startswith('#')}
    json.dump({'color': {t: norm(d) for t, d in THEMES.items()},
      'paper': {'original': {'bg': L['paper'], 'text': L['paper-text']}, 'soft': {'bg': '#F6EEDD', 'text': '#3B3226'}, 'dark': {'bg': PD['paper'], 'text': PD['paper-text'], **{k: v for k, v in PD.items() if k[:2] == 'hl' or k == 'match'}}},
      'shadow': {t: {k: d['shadow-' + k] for k in ('float', 'drag')} for t, d in THEMES.items()},
      'font': {'ui': 'Inter', 'read': 'Source Serif 4', 'code': 'JetBrains Mono'},
      'type': {k: dict(zip(('size', 'line', 'weight'), v)) for k, v in {'note-h1': (26, 34, 600), 'note-h2': (20, 28, 600), 'note-h3': (17, 26, 600), 'note-body': (16, 26, 400), 'dialog-title': (15, 22, 600), 'ui': (13, 20, 400), 'label': (12, 16, 400), 'small': (11, 16, 400), 'code': (14, 22, 400)}.items()},
      'space': [2, 4, 6, 8, 12, 16, 20, 24, 32], 'radius': {'row': 4, 'control': 6, 'card': 8, 'dialog': 12},
      'size': {'titlebar': 36, 'tabs': 34, 'input': 32, 'row': 28, 'button': 28, 'statusbar': 26, 'hit-min': 24, 'sidebar': 256, 'sidebar-min': 200, 'sidebar-max': 400, 'pane-min': 360, 'divider': 1, 'divider-hit': 9, 'note-column': 680, 'ai-card': 360, 'window-min': [960, 600], 'icon': 16, 'icon-stroke': 1.5},
      'motion': {'fast': [80, 'linear'], 'base': [120, 'cubic-bezier(0,0,.2,1)'], 'move': [160, 'cubic-bezier(.4,0,.2,1)'], 'layout': [200, 'cubic-bezier(.4,0,.2,1)'], 'flash': {'hold': 700, 'fade': 500}}, 'drag-threshold': 4, 'edge-zone': 0.25},
      open(os.path.join(ROOT, 'tokens.json'), 'w', encoding='utf-8'), ensure_ascii=False, indent=2)
