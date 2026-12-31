// What island.js and capture.js draw with. Everything moves by CSS inside the SVG, so GitHub plays it like any picture, and it stands still for
// those who have motion switched off.
const FONT = `font-family="'Microsoft YaHei UI','PingFang SC','Noto Sans CJK SC',sans-serif"`;
const INK = '#1b1c1f', DIM = '#686d76', BLUE = '#0067c0';
const f = n => +n.toFixed(2);
const text = (x, y, s, size = 14, fill = INK, more = '') => `<text x="${f(x)}" y="${f(y)}" font-size="${size}" fill="${fill}" ${more}>${s}</text>`;
const rr = (x, y, w, h, r, fill, more = '') => `<rect x="${f(x)}" y="${f(y)}" width="${f(w)}" height="${f(h)}" rx="${r}" fill="${fill}" ${more}/>`;
const poly = (points, fill, more = '') => `<path d="M${points.map(q => q.map(f).join(' ')).join('L')}z" fill="${fill}" ${more}/>`;
const wide = (t, n) => [...t].reduce((a, c) => a + (c.codePointAt(0) < 0x2000 ? .56 : 1), 0) * n;
const B = 'font-weight="600"', MID = 'text-anchor="middle"', END = 'text-anchor="end"';

// ---- what moves
let css, count;
const begin = () => { css = ''; count = 0; };
// stops: [second, declarations, how it goes on from there]; `still`: how it is without motion
const moves = (body, all, stops, still = stops[0][1], ease = 'ease-in-out') => {
  const n = `a${++count}`;
  css += `.${n}{${still};animation:${n} ${all}s ${ease} infinite}@keyframes ${n}{${stops.map(([t, d, how]) => `${f(t / all * 100)}%{${d}${how ? `;animation-timing-function:${how}` : ''}}`).join('')}}\n`;
  return `<g class="${n}">${body}</g>`;
};
// seen from one second to another
const seen = (body, all, spans, still = 0, by = .25) => {
  const s = [];
  for (const [a, b] of spans) {
    if (a > 0) s.push([a, 0], [a + by, 1]); else s.push([0, 1]);
    if (b < all) s.push([b, 1], [b + by, 0]); else s.push([all, 1]);
  }
  if (s[0][0] > 0) s.unshift([0, 0]);
  if (s[s.length - 1][0] < all) s.push([all, s[s.length - 1][1]]);
  return moves(body, all, s.map(([t, o]) => [t, `opacity:${o}`]), `opacity:${still}`, 'linear');
};
const page = (w, h, alt, defs, body) => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${w} ${h}" width="${w}" height="${h}" role="img" aria-label="${alt}" ${FONT}>\n<style>\n${css}@media (prefers-reduced-motion:reduce){*{animation:none!important}}\n</style>\n<defs>${defs}</defs>\n${rr(0, 0, w, h, 14, '#f3f4f7')}\n${body}\n</svg>\n`;
const hand = `<path d="M0 0l0 21l5 -4.6l3.4 7.6l3.6 -1.6l-3.4 -7.5l6.6 -.6z" fill="#fff" stroke="#1b1c1f" stroke-width="1.3" stroke-linejoin="round"/>`;
// something to click with at x, y: a ring that opens at that second
const click = (all, t, x, y) => `<g transform="translate(${f(x)} ${f(y)})">${moves(`<circle r="15" fill="none" stroke="#fff" stroke-width="5" stroke-opacity=".7"/><circle r="15" fill="none" stroke="${BLUE}" stroke-width="2.5"/>`, all, [[0, 'opacity:0;transform:scale(.2)'], [t - .05, 'opacity:0;transform:scale(.2)'], [t, 'opacity:1;transform:scale(.2)'], [t + .45, 'opacity:0;transform:scale(1.2)'], [all, 'opacity:0;transform:scale(.2)']], 'opacity:0', 'ease-out')}</g>`;

module.exports = { INK, DIM, BLUE, B, MID, END, f, text, rr, poly, wide, begin, moves, seen, page, hand, click };
