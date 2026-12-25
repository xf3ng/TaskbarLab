// Draws the pictures of the README in every language: node tools/pictures.js docs
const fs = require('fs'), path = require('path');
const to = process.argv[2] || 'docs';
const TEXT = {
  'zh-Hans': { cloudy: '多云', long: '整条', split: '分段', native: '原生', milk: '奶玻璃', clear: '液态玻璃', merged: '融合',
    longNative: '系统原来的样子', longMilk: '底是安静的一条，内容各在一个胶囊里', longClear: '整条透出壁纸', splitNative: '只留有内容的部分，中间露出壁纸', splitMilk: '壁纸的颜色晕开，文字始终清楚', splitClear: '透出壁纸，边缘有折射和亮边',
    nativeNote: '短灰条是在运行，长条加高亮是当前窗口', mergedNote: '当前应用和窗口连成一体，指到别的应用时标签滑下来', runs: '在运行', over: '鼠标指到', many: '开着多个窗口', front: '当前窗口', idle: '没运行',
    flat: '原生：平的', deep: '立体：有厚度和光影', jump: '鼠标指到：弹起', press: '按下：压进底座' },
  'zh-Hant': { cloudy: '多雲', long: '整條', split: '分段', native: '原生', milk: '奶玻璃', clear: '液態玻璃', merged: '融合',
    longNative: '系統原來的樣子', longMilk: '底是安靜的一條，內容各在一個膠囊裡', longClear: '整條透出桌布', splitNative: '只留有內容的部分，中間露出桌布', splitMilk: '桌布的顏色暈開，文字始終清楚', splitClear: '透出桌布，邊緣有折射和亮邊',
    nativeNote: '短灰條是執行中，長條加醒目提示是目前視窗', mergedNote: '目前的應用和視窗連成一體，指到別的應用時標籤滑下來', runs: '執行中', over: '滑鼠指到', many: '開著多個視窗', front: '目前視窗', idle: '未執行',
    flat: '原生：平的', deep: '立體：有厚度和光影', jump: '滑鼠指到：彈起', press: '按下：壓進底座' },
  en: { cloudy: 'Cloudy', long: 'Whole bar', split: 'Split', native: 'Native', milk: 'Frosted glass', clear: 'Liquid glass', merged: 'Merged',
    longNative: 'as Windows has it', longMilk: 'a quiet band, with everything in capsules on it', longClear: 'the wallpaper shows through all of it', splitNative: 'only what is used, with the wallpaper in between', splitMilk: 'the colours of the wallpaper, and text that is always clear', splitClear: 'the wallpaper, bent and lit at the edges',
    nativeNote: 'short grey mark: running. Long mark and highlight: in front', mergedNote: 'the app in front joins its window; others show a tab', runs: 'running', over: 'under the pointer', many: 'several windows', front: 'in front', idle: 'not running',
    flat: 'Native: flat', deep: '3D: thick, with light', jump: 'Under the pointer: jumps', press: 'Pressed: gives way' },
};
for (const [lang, L] of Object.entries(TEXT)) {
const file = n => path.join(to, `${n}.${lang}.svg`);
let id = 0;
fs.mkdirSync(to, { recursive: true });
const FONT = `font-family="'Microsoft YaHei UI','PingFang SC','Noto Sans CJK SC',sans-serif"`;
const text = (x, y, s, size = 14, fill = '#1b1c1f', more = '') => `<text x="${x}" y="${y}" font-size="${size}" fill="${fill}" ${more}>${s}</text>`;
const rr = (x, y, w, h, r, fill, more = '') => `<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="${r}" fill="${fill}" ${more}/>`;

// ---- icons of no program in particular, 24 wide around 0,0. [colour, colour of its side, sign]
const W = 'fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"';
const ICONS = {
  folder: ['#f7b731', '#b57a0c', `<path d="M-7 -4h4l2 2h8v7h-14z" fill="#fff"/>`],
  web: ['#2d8cf0', '#17579c', `<circle r="6.5" ${W}/><path d="M-6.5 0h13M0 -6.5c4 4 4 9 0 13c-4 -4 -4 -9 0 -13" ${W} style="stroke-width:1.5"/>`],
  mail: ['#3867d6', '#1f3d8a', `<path d="M-7 -4.5h14v9h-14zM-7 -4l7 5l7 -5" ${W} style="stroke-width:1.7"/>`],
  chat: ['#20bf6b', '#0f7a41', `<path d="M-6.5 -5h13v8h-7l-3.5 3v-3h-2.5z" fill="#fff"/>`],
  term: ['#3a3f4b', '#15181e', `<path d="M-6 -4l4 4l-4 4M1 4.5h5" ${W}/>`],
  music: ['#eb3b5a', '#96162f', `<path d="M-3 5v-9l7 -2v9" ${W}/><circle cx="-4.6" cy="5" r="2.2" fill="#fff"/><circle cx="2.4" cy="3" r="2.2" fill="#fff"/>`],
};
const NAMES = Object.keys(ICONS);
const icon = (n, x, y, s = 1) => `<g transform="translate(${x} ${y}) scale(${s})"><rect x="-12" y="-12" width="24" height="24" rx="5.5" fill="${ICONS[n][0]}"/>${ICONS[n][2]}</g>`;
// the same with thickness
const deep = (n, x, y, s = 1, skew = -5) => {
  let o = `<g transform="translate(${x} ${y}) scale(${s}) skewY(${skew})">`;
  for (let k = 5; k > 0; k--) o += `<rect x="${-12 + k * 0.5}" y="${-12 + k * 0.75}" width="24" height="24" rx="5.5" fill="${ICONS[n][1]}"/>`;
  return o + `<rect x="-12" y="-12" width="24" height="24" rx="5.5" fill="${ICONS[n][0]}"/><rect x="-12" y="-12" width="24" height="24" rx="5.5" fill="url(#gloss)"/>${ICONS[n][2]}</g>`;
};
const start = (x, y) => [[-10, -10], [0.8, -10], [-10, 0.8], [0.8, 0.8]].map(([a, b]) => rr(x + a, y + b, 9.2, 9.2, 1.4, '#1f8fe8')).join('');
const cloud = (x, y) => `<circle cx="${x + 5}" cy="${y - 5}" r="6.5" fill="#ffb52e"/><path d="M${x - 9} ${y + 8}a5 5 0 0 1 1 -10a7 7 0 0 1 13 -1a5.5 5.5 0 0 1 1 11z" fill="#eef4fb" stroke="#b9c7d8" stroke-width=".6"/>`;

const DEFS = `<defs>
<linearGradient id="sky" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#5b78a8"/><stop offset=".45" stop-color="#d59a7e"/><stop offset="1" stop-color="#7a4b63"/></linearGradient>
<linearGradient id="gloss" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#fff" stop-opacity=".38"/><stop offset=".5" stop-color="#fff" stop-opacity="0"/></linearGradient>
<linearGradient id="rim" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#fff" stop-opacity=".95"/><stop offset=".5" stop-color="#fff" stop-opacity=".25"/><stop offset="1" stop-color="#fff" stop-opacity=".75"/></linearGradient>
<filter id="milk" x="-5%" y="-30%" width="110%" height="160%"><feGaussianBlur stdDeviation="16"/></filter>
<g id="wall"><rect width="900" height="130" fill="url(#sky)"/>
<path d="M0 74C90 40 150 92 250 62S420 30 520 70S700 96 900 48V130H0z" fill="#c8643c"/>
<path d="M0 98C120 70 200 118 330 88S560 78 640 104S800 84 900 100V130H0z" fill="#6d2f3c"/>
<circle cx="700" cy="30" r="15" fill="#ffe3b0"/><path d="M60 130l26 -52l24 52zM100 130l20 -38l20 38zM420 130l22 -46l22 46zM780 130l26 -56l26 56zM826 130l18 -36l18 36z" fill="#3b2230"/></g></defs>`;
const page = (w, h, body) => `<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 ${w} ${h}" width="${w}" height="${h}" ${FONT}>\n${DEFS}\n${rr(0, 0, w, h, 14, '#f3f4f7')}\n${body}\n</svg>\n`;

// ---- 1: layouts and materials
function screen(x, y, trim, kind) {
  const n = `s${++id}`, H = 118, T = 66; // the bar is 48 high, at the lower edge
  const parts = trim ? [[6, 116], [268, 364], [716, 178]] : [[0, 900]];
  const shape = parts.map(([a, w]) => trim ? rr(a, T + 4, w, 40, 12, '#fff') : rr(a, T, w, 52, 0, '#fff')).join('');
  let o = `<clipPath id="${n}"><rect width="900" height="${H}" rx="10"/></clipPath><clipPath id="${n}b">${shape}</clipPath><g transform="translate(${x} ${y})"><g clip-path="url(#${n})"><use href="#wall"/>`;
  const caps = [[6, 116], [268, 344], [716, 178]];
  if (kind == 'native') o += shape.replace(/fill="#fff"/g, 'fill="#e6e7ea" fill-opacity=".97"');
  if (kind == 'milk') o += `<g clip-path="url(#${n}b)"><g filter="url(#milk)"><use href="#wall"/></g><rect y="${T}" width="900" height="60" fill="#fff" opacity="${trim ? .56 : .34}"/></g>`;
  if (kind == 'milk' && !trim) o += caps.map(([a, w]) => rr(a, T + 4, w, 40, 12, '#fff', 'fill-opacity=".36"') + `<rect x="${a + .7}" y="${T + 4.7}" width="${w - 1.4}" height="38.6" rx="11.3" fill="none" stroke="url(#rim)" stroke-width="1.2"/>`).join('');
  if (kind == 'clear') o += `<g clip-path="url(#${n}b)"><use href="#wall" transform="translate(-27 -14) scale(1.06 1.1)"/><rect y="${T}" width="900" height="60" fill="#fff" opacity=".16"/></g>`;
  if (kind != 'native') o += parts.map(([a, w]) => trim ? `<rect x="${a + .7}" y="${T + 4.7}" width="${w - 1.4}" height="38.6" rx="11.3" fill="none" stroke="url(#rim)" stroke-width="${kind == 'clear' ? 1.8 : 1.2}"/>` : `<path d="M0 ${T + .5}H900" stroke="#fff" stroke-opacity=".7"/>`).join('');
  const m = T + 24, ink = kind == 'clear' ? '#fff' : '#1b1c1f';
  o += cloud(28, m) + text(50, m - 3, '15°C', 11, ink) + text(50, m + 12, L.cloudy, 11, ink);
  o += start(296, m);
  NAMES.forEach((k, i) => { o += icon(k, 350 + i * 46, m) + (i < 5 ? rr(347 + i * 46, m + 16, 6, 2.6, 1.3, ink, 'opacity=".5"') : ''); });
  if (trim) for (const a of [0, 5]) for (const b of [-5, 0, 5]) o += `<circle cx="${617 + a}" cy="${m + b}" r="1.2" fill="${ink}" opacity=".5"/>`;
  o += `<g fill="none" stroke="${ink}" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M734 ${m + 2}l5 -5l5 5"/><path d="M762 ${m - 1}a10 10 0 0 1 14 0M765 ${m + 2.5}a6 6 0 0 1 8 0"/><path d="M793 ${m - 2}h3l4 -4v12l-4 -4h-3zM804 ${m - 3}a5 5 0 0 1 0 6"/></g><circle cx="769" cy="${m + 5.5}" r="1.4" fill="${ink}"/>`;
  o += text(882, m - 3, '14:08', 11, ink, 'text-anchor="end"') + text(882, m + 12, '2026/12/25', 11, ink, 'text-anchor="end"');
  return o + '</g></g>';
}
const rows = [false, true].flatMap(t => ['native', 'milk', 'clear'].map(k => [`${t ? L.split : L.long} · ${L[k]}`, L[(t ? 'split' : 'long') + { native: 'Native', milk: 'Milk', clear: 'Clear' }[k]], t, k]));
const wide = (t, n) => [...t].reduce((a, c) => a + (c.codePointAt(0) < 0x2000 ? .58 : 1), 0) * n;
fs.writeFileSync(file('materials'), page(948, rows.length * 158 + 22, rows.map(([a, b, t, k], i) => text(26, 36 + i * 158, a, 15, '#1b1c1f', 'font-weight="600"') + text(26 + wide(a, 15.6) + 12, 36 + i * 158, b, 13, '#686d76') + screen(24, 46 + i * 158, t, k)).join('\n')));

// ---- 2: how the state of an app is told
function state(x, title, note, merged) {
  const w = 440, bar = 178, m = bar + 48, u = 1.9, at = [70, 170, 270, 370], names = ['folder', 'chat', 'web', 'music'];
  const n = `m${++id}`;
  let o = text(x + 2, 36, title, 15, '#1b1c1f', 'font-weight="600"') + text(x + 2, 58, note, 13, '#686d76');
  o += `<clipPath id="${n}"><rect width="${w}" height="200" rx="10"/></clipPath><g transform="translate(${x} 74)"><g clip-path="url(#${n})"><rect width="${w}" height="200" fill="url(#sky)"/>`;
  // the window that is in front
  o += rr(24, 14, w - 48, merged ? 110 : 92, 9, '#fff') + rr(40, 30, 130, 9, 4.5, '#dfe2e8') + rr(40, 50, 300, 7, 3.5, '#eceef2') + rr(40, 66, 260, 7, 3.5, '#eceef2') + rr(40, 82, 200, 7, 3.5, '#eceef2');
  const top = 112;
  o += merged ? `<rect y="${top}" width="${w}" height="90" fill="#d9d2d3"/>` : `<rect y="${top}" width="${w}" height="90" fill="#e3e4e8"/><path d="M0 ${top + .5}H${w}" stroke="#fff"/>`;
  const tab = (c, deepness, fill) => { const a = 34, d = deepness, r = 11, f = 9; return `<path d="M${c - a - f} ${top}q${f} 0 ${f} ${f}V${top + d - r}q0 ${r} ${r} ${r}H${c + a - r}q${r} 0 ${r} -${r}V${top + f}q0 -${f} ${f} -${f}z" fill="${fill}"/>`; };
  if (merged) {
    o += tab(at[1] + 9, 66, '#b9b6bb').replace('/>', ' opacity=".75"/>') + tab(at[1], 74, '#f3f3f5') + tab(at[2], 76, '#fff');
    o += rr(0, top - 1, w, 1.4, 0, '#fff');
  } else {
    o += rr(at[2] - 36, top + 6, 72, 74, 7, '#fff', 'opacity=".8"');
  }
  names.forEach((k, i) => { o += icon(k, at[i], top + 36 - (merged && i == 1 ? 4 : 0), u * (merged && i == 1 ? 1.06 : 1)); });
  const y = top + 66;
  for (const i of [0, 1]) o += rr(at[i] - 6, y, 12, 4.5, 2.2, '#6d6b72');
  o += rr(at[2] - (merged ? 11 : 15), y, merged ? 22 : 30, 4.5, 2.2, '#0067c0');
  if (merged) o += `<path d="M${at[1] + 10} ${top + 44}l0 21l5 -4.6l3.4 7.6l3.6 -1.6l-3.4 -7.5l6.6 -.6z" fill="#fff" stroke="#1b1c1f" stroke-width="1.3" stroke-linejoin="round"/>`;
  o += '</g>';
  [[L.runs], merged ? [L.over, L.many] : [L.runs], [L.front], [L.idle]].forEach((t, i) => t.forEach((v, k) => { o += text(at[i], 220 + k * 17, v, 12, '#4b5059', 'text-anchor="middle"'); }));
  return o + '</g>';
}
fs.writeFileSync(file('states'), page(948, 330, state(24, L.native, L.nativeNote, false) + state(484, L.merged, L.mergedNote, true)));

// ---- 3: flat and with depth
{
  const cell = (x, title, body) => `<g transform="translate(${x} 24)">${rr(0, 0, 210, 150, 10, '#fff')}${rr(0, 88, 210, 62, 0, '#e3e4e8')}<path d="M0 88H210" stroke="#cfd2d8"/>${body}</g>` + text(x + 105, 200, title, 14, '#1b1c1f', 'text-anchor="middle"');
  const hand = (x, y) => `<path d="M${x} ${y}l0 21l5 -4.6l3.4 7.6l3.6 -1.6l-3.4 -7.5l6.6 -.6z" fill="#fff" stroke="#1b1c1f" stroke-width="1.3" stroke-linejoin="round"/>`;
  fs.writeFileSync(file('icons'), page(948, 222,
    cell(24, L.flat, icon('mail', 105, 118, 1.7)) +
    cell(254, L.deep, deep('mail', 105, 115, 1.7)) +
    cell(484, L.jump, deep('mail', 105, 92, 1.85, -8) + hand(120, 100)) +
    cell(714, L.press, deep('mail', 105, 121, 1.5, -2) + hand(118, 122))));
}
}

// ---- the icon of the program, as it draws it itself
{
  const r = (l, t, x, b, rad, fill, more = '') => `<rect x="${l}" y="${t}" width="${x - l}" height="${b - t}" rx="${rad}" fill="${fill}" ${more}/>`;
  fs.writeFileSync(path.join(to, 'logo.svg'), `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256" width="256" height="256"><defs><linearGradient id="sky" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#52adfd"/><stop offset="1" stop-color="#1962db"/></linearGradient></defs>
` + r(8, 26, 248, 252, 52, '#09306e') + r(8, 4, 248, 230, 52, '#aad8ff') + r(8, 10, 248, 230, 50, 'url(#sky)') + r(58, 44, 198, 128, 16, '#fff', 'opacity=".42"') + r(58, 44, 198, 66, 11, '#fff', 'opacity=".5"') + r(32, 156, 224, 214, 20, '#96acc8') + r(32, 146, 224, 204, 20, '#fff') + r(50, 158, 88, 194, 9, '#166cdc') + r(109, 158, 147, 194, 9, '#1ca66a') + r(168, 158, 206, 194, 9, '#f59e1c') + '\n</svg>\n');
}
