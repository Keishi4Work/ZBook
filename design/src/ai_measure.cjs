// Đo chiều cao artboard co theo nội dung (có data-auto), ghi src/ai-heights.json
const { chromium } = require('playwright'); const fs = require('fs'); const P = __dirname + '/../canvas/project';
(async () => { const css = fs.readFileSync(P + '/shared/zbook.css', 'utf8'), px = process.env.HTTPS_PROXY, b = await chromium.launch(px ? { proxy: { server: px } } : {}), pg = await b.newPage(), out = {};
  for (const n of fs.readdirSync(P + '/ai')) { const t = fs.readFileSync(`${P}/ai/${n}`, 'utf8'); if (!t.includes('data-auto')) continue;
    await pg.setContent(`<!doctype html><meta charset=utf-8>${t.match(/<helmet>([\s\S]*)<\/helmet>/)[1]}<style>${css}</style>${t.match(/<\/helmet>([\s\S]*)<\/x-dc>/)[1]}`); await pg.evaluate(() => document.fonts.ready);
    out['ai/' + n.replace('.dc.html', '')] = Math.ceil(await pg.evaluate(() => document.querySelector('[data-auto]').getBoundingClientRect().height)); }
  fs.writeFileSync(__dirname + '/ai-heights.json', JSON.stringify(out, null, 1)); console.log(Object.keys(out).length, 'artboard'); await b.close(); })();
