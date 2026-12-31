// Draws the moving pictures of the island for the README in every language: node tools/island.js docs
// The lighthouse has the numbers of src/island/lighthouse.rs, the card those of face.rs and looks.rs.
const fs = require('fs'), path = require('path');
const { INK, DIM, BLUE, B, MID, END, f, text, rr, poly, wide, begin, moves, seen, page, hand, click } = require('./moving.js');
const to = process.argv[2] || 'docs';
const TEXT = {
  'zh-Hans': {
    tiles: [['灯色是消息', '来新消息时，光束扫一圈'], ['远近是内存', '用得越多离得越远|90% 起海水变橙'], ['摇晃是处理器', '越忙晃得越大'], ['右边的船是上传', '超过 1 MB/s 变大|传完驶向海平线'], ['左边抛锚是下载', '同样超过 1 MB/s 变大'], ['滚轮定专注', '一颗星 5 分钟|天亮就是时间到']],
    lamps: ['正在播放', '完成', '电量低', '没有消息'], day: '时间到', minutes: n => `${n} 分钟`,
    steps: [['点一下灯塔', '或按 F8，卡片从任务栏升起'], ['点“任务栏外观”', '卡片滑到第二页'], ['选一个，任务栏马上变', '满意就点“保存”']],
    song: ['海边的夜晚', '灯塔乐队'], shot: '截图', keys: 'F1', cpu: '处理器', memory: '内存 9.6 GB', look: '任务栏外观', now: '分段 · 奶玻璃',
    undo: '还原', save: '保存', layout: ['布局', '原生', '分段'], glass: ['材质', '原生', '奶玻璃'], color: ['玻璃颜色', '原色'],
    lines: [['图标', '平面', '立体'], ['当前窗口', '原生', '融合'], ['节日', '无', '圣诞', '羊年春节'], ['飘落', '关', '雪花', '花瓣']], more: ['更多设置', '快捷键、开机启动、语言'], cloudy: '多云' },
  'zh-Hant': {
    tiles: [['燈色是訊息', '來新訊息時，光束掃一圈'], ['遠近是記憶體', '用得越多離得越遠|90% 起海水變橙'], ['搖晃是處理器', '越忙晃得越大'], ['右邊的船是上傳', '超過 1 MB/s 變大|傳完駛向海平線'], ['左邊拋錨是下載', '同樣超過 1 MB/s 變大'], ['滾輪定專注', '一顆星 5 分鐘|天亮就是時間到']],
    lamps: ['正在播放', '完成', '電量低', '沒有訊息'], day: '時間到', minutes: n => `${n} 分鐘`,
    steps: [['點一下燈塔', '或按 F8，卡片從工作列升起'], ['點「工作列外觀」', '卡片滑到第二頁'], ['選一個，工作列馬上變', '滿意就點「儲存」']],
    song: ['海邊的夜晚', '燈塔樂隊'], shot: '截圖', keys: 'F1', cpu: '處理器', memory: '記憶體 9.6 GB', look: '工作列外觀', now: '分段 · 奶玻璃',
    undo: '還原', save: '儲存', layout: ['佈局', '原生', '分段'], glass: ['材質', '原生', '奶玻璃'], color: ['玻璃顏色', '原色'],
    lines: [['圖示', '平面', '立體'], ['目前視窗', '原生', '融合'], ['節日', '無', '聖誕', '羊年春節'], ['飄落', '關', '雪花', '花瓣']], more: ['更多設定', '快速鍵、開機啟動、語言'], cloudy: '多雲' },
  en: {
    tiles: [['Lamp: what is new', 'something new turns|the beam once'], ['Distance: memory', 'farther with more in use,|orange from 90% on'], ['Swaying: processor', 'the busier, the wider'], ['Ship right: upload', 'larger from 1 MB/s,|sails off when done'], ['At anchor: download', 'larger from 1 MB/s, too'], ['Wheel: focus timer', 'a star is 5 minutes,|by day the time is up']],
    lamps: ['Playing', 'Done', 'Low battery', 'Nothing new'], day: 'Time is up', minutes: n => `${n} min`,
    steps: [['Click the lighthouse', 'or press F8, and the card opens'], ['Click “Taskbar look”', 'the card slides to its second page'], ['Choose, and see it at once', 'click “Save” to keep it']],
    song: ['Night at the sea', 'The Lighthouses'], shot: 'Capture', keys: 'F1', cpu: 'CPU', memory: 'Memory 9.6 GB', look: 'Taskbar look', now: 'Split · Frosted',
    undo: 'Undo', save: 'Save', layout: ['Layout', 'Native', 'Split'], glass: ['Material', 'Native', 'Frosted'], color: ['Glass color', 'None'],
    lines: [['Icons', 'Flat', '3D'], ['App in use', 'Native', 'Merged'], ['Festive', 'None', 'Christmas', 'Goat Year'], ['Falling', 'Off', 'Snow', 'Petals']], more: ['More settings', 'Keys, startup, language'], cloudy: 'Cloudy' },
};
// ---- the lighthouse, in a square of 32
const TOP = 1.8, AXIS = 14.5;
const LAMP = { rest: '#ffc53d', track: '#ff5fa2', done: '#58d68d', low: '#ff4d3d' };
const away = m => [AXIS + 1.5 * m, 1 - .5 * m];
const stand = m => { const [x, k] = away(m); return `transform:translate(${f(x - AXIS * k)}px,${f(TOP - TOP * k)}px) scale(${f(k)})`; };
const waters = m => { const k = away(m)[1], foot = TOP + 25.2 * k; return [foot - 1.1 * k, Math.min(23.4, Math.max(17, foot + 2.6))]; };
const wave = (top, by) => `M1 60V${top}` + Array.from({ length: 49 }, (_, i) => `L${f(1.5 + 29 * i / 48)} ${f(top - by * Math.sin(i / 48 * 6 * Math.PI))}`).join('') + 'V60z';
const shore = night => {
  const c = night ? ['#686476', '#524e64', '#545c7a', '#3c4360'] : ['#f4d593', '#dcb36a', '#9a9eab', '#6d7282'];
  return `<path d="M1.6 28.6C3.6 24.4 7 21.9 13.5 21.9S25.5 24 28.6 28.6z" fill="${c[0]}"/><path d="M18 22.2C22.5 22.9 26.2 25 28.6 28.6H17z" fill="${c[1]}"/>` + poly([[20.9, 26.4], [20.9, 25.6], [21.8, 22], [23.6, 20.9], [25.6, 22.4], [26.8, 25.6], [26.8, 26.4]], c[2]) + poly([[23.6, 20.9], [25.6, 22.4], [26.8, 25.6], [26.8, 26.4], [23.6, 26.4]], c[3]);
};
const lampAt = c => rr(10.7, 6.2, 7.6, 5, 0, c);
const tower = (night, lamp = lampAt(LAMP.rest)) => poly([[10.2, 12.2], [18.8, 12.2], [20.8, 27], [8.2, 27]], night ? '#d5dcf0' : '#fff') + poly([[15.2, 12.2], [18.8, 12.2], [20.8, 27], [16, 27]], '#d3dce7') + poly([[9.6, 15.7], [19.4, 15.7], [20.02, 19.4], [8.98, 19.4]], '#ef4d4d') + poly([[15.45, 15.7], [19.4, 15.7], [20.02, 19.4], [15.67, 19.4]], '#d23a3a') + poly([[9.3, 6.7], [14.5, 1.8], [19.7, 6.7]], '#ef4d4d') + rr(8.9, 10.9, 11.2, 1.9, 0, night ? '#8090b8' : '#33415c') + lamp;
const SEA = `<clipPath id="sea"><path d="M1.5 0H30.5V27.5a3 3 0 0 1 -3 3H4.5a3 3 0 0 1 -3 -3z"/></clipPath>`;
// `parts`: what is put in place of the usual ones; `m`: the memory in use, or stops [second, share]
const house = ({ m = .3, all = 1, tall = tower(false), lean = x => x, ship = '' }) => {
  const s = Array.isArray(m) ? m : null, still = s ? s[0][1] : m;
  const by = (body, of) => s ? moves(body, all, s.map(([t, v]) => [t, of(v)]), of(still)) : `<g style="${of(still)}">${body}</g>`;
  const y = k => v => `transform:translateY(${f(waters(v)[k])}px)`;
  const warm = (blue, orange) => s ? blue + moves(orange, all, s.map(([t, v]) => [t, `opacity:${v >= .9 ? 1 : 0}`])) : blue;
  return `<g clip-path="url(#sea)">${by(warm(rr(0, 0, 32, 60, 0, '#86c1f9'), rr(0, 0, 32, 60, 0, '#ffb67d')), y(0))}</g>` + by(shore(false) + lean(tall), stand)
    + `<g clip-path="url(#sea)">${by(warm(`<path d="${wave(0, .55)}" fill="#2f8ff0"/>`, `<path d="${wave(0, .55)}" fill="#ff8a3d"/>`), y(1)).replace(/^<g /, '<g opacity=".9" ')}</g>${ship}`;
};
const beam = (c, id) => [`<linearGradient id="${id}" gradientUnits="userSpaceOnUse" x1="14.5" y1="0" x2="31.5" y2="0"><stop offset="0" stop-color="${c}" stop-opacity=".95"/><stop offset="1" stop-color="${c}" stop-opacity="0"/></linearGradient>`, `<path d="M14.5 8.6L18 8.6L31.5 3V15L18 8.9z" fill="url(#${id})"/>`];
const boat = poly([[.7, -10], [.7, -.2], [-4.7, -.2]], '#33415c') + poly([[.7, -8.6], [4.6, -.2], [.7, -.2]], '#33415c') + poly([[-.2, -7.6], [-.2, -.9], [-3.5, -.9]], '#fff') + poly([[1.2, -6.3], [3.6, -.9], [1.2, -.9]], '#ffd696') + poly([[-4.9, -.2], [5, -.2], [3.4, 2.7], [-3.4, 2.7]], '#924a28');
const hook = rr(-.65, 0, 1.3, 6, 0, '#fff') + rr(-2, 1.2, 4, 1.1, 0, '#fff') + `<path d="M3.4 3.2A3.4 3.4 0 0 1 -3.4 3.2L-2.8 2.95A2.9 2.9 0 0 0 2.8 2.95z" fill="#fff"/>`;

for (const [lang, L] of Object.entries(TEXT)) {
  // ---------------------------------------------------------------- 1: what the lighthouse tells
  begin();
  let defs = SEA + `<linearGradient id="glass" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#dfe8f3"/><stop offset="1" stop-color="#f1e6e1"/></linearGradient><linearGradient id="night" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#0f1b3d"/><stop offset="1" stop-color="#2a3f78"/></linearGradient><linearGradient id="day" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#8ec5f5"/><stop offset="1" stop-color="#ffd9a0"/></linearGradient><clipPath id="sky"><rect x="1.5" y="1" width="29" height="29.5" rx="5"/></clipPath>`;
  const tell = (k, picture, says) => {
    const x = 24 + k % 3 * 304, y = 24 + (k / 3 | 0) * 150, [title, note] = L.tiles[k];
    return `<g transform="translate(${x} ${y})">${rr(0, 0, 292, 138, 12, '#fff')}${rr(10, 10, 118, 118, 12, 'url(#glass)')}<g transform="translate(15.4 15.4) scale(3.35)">${picture}</g>`
      + text(140, 34, title, lang == 'en' ? 12.5 : 15, INK, B) + note.split('|').map((s, i) => text(140, 56 + i * 17, s, 12, DIM)).join('') + says + '</g>';
  };
  const says = (s, c = BLUE) => text(140, 118, s, 17, c, B);
  const body = [];
  { // the lamp
    const all = 12, kinds = [['track', '#c2377a'], ['done', '#1d8a4e'], ['low', '#cf3325'], ['rest', '#9a6b00']], part = all / 4;
    let lamps = lampAt(LAMP.rest), beams = '', words = '';
    kinds.forEach(([k, deep], i) => {
      const a = i * part, b = a + part;
      lamps += seen(lampAt(LAMP[k]), all, [[a, b]], i == 0 ? 1 : 0, .1);
      words += seen(says(L.lamps[i], deep), all, [[a, b]], i == 0 ? 1 : 0, .1);
      if (k == 'rest') return;
      const [d, p] = beam(LAMP[k], `beam${i}`);
      defs += d;
      // it goes round once, seen from in front, as in `turn`
      const turn = Array.from({ length: 13 }, (_, n) => { const t = n / 12; return [a + .3 + t * 1.8, `transform:translateX(14.5px) scaleX(${f(Math.cos(t * t * (3 - 2 * t) * 2 * Math.PI))}) translateX(-14.5px)`]; });
      beams += seen(moves(p, all, [[0, turn[0][1]], ...turn, [all, turn[0][1]]], turn[0][1], 'linear'), all, [[a + .15, b - .4]], i == 0 ? 1 : 0, .2);
    });
    body.push(tell(0, house({ tall: tower(false, lamps + beams) }), words));
  }
  { // the memory
    const all = 12, m = [.3, .6, .92], stops = [[0, .3], [3, .3], [4, .6], [7, .6], [8, .92], [11, .92], [12, .3]];
    body.push(tell(1, house({ m: stops, all }), m.map((v, i) => seen(says(`${v * 100}%`, i == 2 ? '#b04a00' : BLUE), all, [[[0, 3.4], [3.5, 7.4], [7.5, 11.4]][i]], i == 0 ? 1 : 0, .1)).join('')));
  }
  { // the processor: 2.6 seconds there and back
    const all = 15.6, marks = [['10%', 0], ['50%', 4], ['90%', 7.5]], s = [];
    marks.forEach(([, far], i) => { for (let n = 0; n < 2; n++) for (let q = 0; q < 4; q++) s.push([i * 5.2 + n * 2.6 + q * .65, `transform:translate(14.5px,27px) rotate(${[0, far, 0, -far][q]}deg) translate(-14.5px,-27px)`, q % 2 ? 'ease-in' : 'ease-out']); });
    s.push([all, s[0][1]]);
    const lean = x => moves(x, all, s); // slow at the ends and quick in the middle
    body.push(tell(2, house({ lean }), marks.map(([w], i) => seen(says(w), all, [[i * 5.2, i * 5.2 + 5.1]], i == 0 ? 1 : 0, .1)).join('')));
  }
  { // ships: one comes over the right edge, the other one from the horizon, and both leave for the horizon
    const all = 12, m = .3, [horizon, front] = waters(m), y = front + .3;
    const at = (x, y, k) => `transform:translate(${f(x)}px,${f(y)}px) scale(${f(k)})`;
    const x = [k => 30.2 - 5 * k, k => 1.8 + 5 * k], [S, G] = [.92, 1.3];
    const far = i => at(x[i](S), Math.min(horizon + 1, y), S * .25);
    const sails = i => [[0, i ? far(1) : at(x[0](S) + 10.2 * S, y, S)], [1.8, at(x[i](S), y, S)], [4.8, at(x[i](S), y, S)], [5.6, at(x[i](G), y, G)], [8.6, at(x[i](G), y, G)], [9.2, at(x[i](S), y, S)], [11.2, far(i)], [all, far(i)]];
    const hull = i => seen(moves(boat, all, sails(i), at(x[i](S), y, S)), all, [[i ? .1 : 0, 10.9]], 1, .4);
    const speed = (sign, a, b) => seen(says(`${sign} ${a}`), all, [[1.2, 5]], 1, .1) + seen(says(`${sign} ${b}`), all, [[5.1, 8.8]], 0, .1);
    body.push(tell(3, house({ m, ship: `<g clip-path="url(#sea)">${hull(0)}</g>` }), speed('↑', '620 KB/s', '3.2 MB/s')));
    const down = (k, big) => at(x[1](big ? G : S) - .2, 30 - 6.6 * k, k), rope = [.88, 1.05];
    const anchor = seen(moves(hook, all, [[0, down(rope[0])], [4.8, down(rope[0])], [5.6, down(rope[1], true)], [8.6, down(rope[1], true)], [9.2, down(rope[0])], [all, down(rope[0])]]), all, [[2, 8.9]], 1, .4);
    body.push(tell(4, house({ m, ship: anchor + hull(1) }), speed('↓', '850 KB/s', '12 MB/s')));
  }
  { // the timer: five stars come with the wheel, and go out one by one until it is day
    const all = 14, SKY = [[4.6, 5.2], [24.4, 4.2], [27.4, 11.4], [5.4, 13.2], [22.8, 14.6]], N = SKY.length;
    const star = ([x, y]) => poly([[0, -1.8], [.5, -.5], [1.8, 0], [.5, .5], [0, 1.8], [-.5, .5], [-1.8, 0], [-.5, -.5]].map(([u, v]) => [x + u, y + v]), '#fff3c4');
    const come = i => .6 + i * .45, go = i => 4.6 + (N - 1 - i) * 1.4;
    const land = night => shore(night) + tower(night);
    const before = c => `<path d="${wave(25.4, .5)}" fill="${c}" opacity=".8"/>${rr(0, 27.8, 32, 6, 0, c)}`;
    const dawn = [[0, 'opacity:0'], [4.6, 'opacity:0'], [go(0), 'opacity:.75'], [go(0) + .6, 'opacity:1'], [13.2, 'opacity:1'], [all, 'opacity:0']];
    const picture = `<g clip-path="url(#sky)">${rr(0, 0, 32, 32, 0, 'url(#night)')}${moves(rr(0, 0, 32, 32, 0, 'url(#day)'), all, dawn)}${SKY.map((q, i) => seen(star(q), all, [[come(i), go(i)]], 1, .2)).join('')}${seen('<circle cx="25" cy="20.5" r="4.4" fill="#ffe08a"/>', all, [[go(0) + .2, 13.2]], 0, .5)}${land(true)}${moves(land(false), all, dawn)}${before('#1f5fb8')}${moves(before('#2f8ff0'), all, dawn)}</g>`;
    let w = '';
    for (let n = 1; n <= N; n++) w += seen(says(L.minutes(n * 5)), all, n == N ? [[come(N - 1), go(N - 1)]] : [[come(n - 1), come(n) - .1], [go(n), go(n - 1) - .1]], n == N ? 1 : 0, .1);
    body.push(tell(5, picture, w + seen(says(L.day, '#1d8a4e'), all, [[go(0) + .1, 13.2]], 0, .1)));
  }
  fs.mkdirSync(to, { recursive: true });
  fs.writeFileSync(path.join(to, `island.${lang}.svg`), page(948, 336, L.tiles.map(t => t[0]).join(', '), defs, body.join('\n')));

  // ---------------------------------------------------------------- 2: the card and its two pages
  begin();
  const ALL = 17, H = 566, BAR = H - 60, CX = 640; // where the island is
  const [OPEN, SLIDE, PICK, KEEP, SHUT] = [1.6, 5.4, 8.4, 11.2, 14.4];
  const W = 360, HIGH = 467, FIRST = 314, P = 12, R = 348, rest = HIGH - FIRST;
  const plate = (l, t, r, b, more = 'stroke="#fff" stroke-opacity=".75"') => rr(l + .5, t + .5, r - l - 1, b - t - 1, 7, '#fff', `fill-opacity=".5" ${more}`);
  const line = (d, c = INK, w = 1.5) => `<path d="${d}" fill="none" stroke="${c}" stroke-width="${w}" stroke-linecap="round" stroke-linejoin="round"/>`;
  const at = (x, y, s) => `<g transform="translate(${f(x)} ${f(y)})">${s}</g>`;
  const crop = c => line('M-4 -8V4H8M-8 -4H4V8', c, 1.6);
  const pin = line('M2 -7L7 -2L3.5 -1L.5 5L-5 -.5L1 -3.5zM-2.5 2.5L-7 7', INK, 1.4), letters = text(-8, 5, 'A', 14, INK) + text(0, 5, 'A', 11, INK);
  // the first page; y is that of face.rs with music
  const snap = [72, 136], load = [144, 200], host = [208, 252], look = [260, 302], shot = wide(L.shot, 13) + 40;
  let one = plate(P, 12, R, 64) + rr(18, 18, 40, 40, 6, 'url(#cover)') + at(38, 38, line('M-4 6V-6L6 -8V4', '#fff', 1.8) + '<circle cx="-6" cy="6" r="2.4" fill="#fff"/><circle cx="4" cy="4" r="2.4" fill="#fff"/>')
    + text(70, 34, L.song[0], 14, INK, B) + text(70, 50, L.song[1], 12, DIM) + rr(70, 57, 154, 2.5, 1.2, '#fff') + `<g transform="translate(70 0)">${moves(rr(0, 57, 154, 2.5, 1.2, BLUE), ALL, [[0, 'transform:scaleX(.3)'], [ALL, 'transform:scaleX(.42)']], 'transform:scaleX(.36)', 'linear')}</g>`
    + at(250, 38, line('M-6 -6V6', INK, 2) + poly([[6, -6], [-3, 0], [6, 6]], INK)) + rr(270, 22, 32, 32, 7, BLUE) + rr(281, 32, 3.4, 12, 1, '#fff') + rr(287.6, 32, 3.4, 12, 1, '#fff') + at(322, 38, line('M6 -6V6', INK, 2) + poly([[-6, -6], [3, 0], [-6, 6]], INK));
  one += plate(P, ...[snap[0], R, snap[1]]) + at(38, 104, crop(BLUE)) + text(62, 101, L.shot, 14, INK, B) + text(62, 119, L.keys, 11.5, DIM);
  one += plate(338 - shot - 80, 86, 338 - shot - 44, 122) + at(338 - shot - 62, 104, letters) + plate(338 - shot - 40, 86, 338 - shot - 4, 122) + at(338 - shot - 22, 104, pin) + rr(338 - shot, 86, shot, 36, 7, BLUE) + at(338 - shot + 19, 104, `<g transform="scale(.8)">${crop('#fff')}</g>`) + text(338 - shot + 32, 109, L.shot, 13, '#fff', B);
  const curve = [.2, .24, .18, .3, .5, .42, .3, .35, .62, .8, .55, .4, .46, .38].map((v, i) => [84 + i * 6, 184 - v * 30]);
  one += plate(P, load[0], 176, load[1]) + text(24, 167, '38%', 15, INK, B) + text(24, 187, L.cpu, 11.5, DIM) + poly([...curve, [162, 189], [84, 189]], BLUE, 'opacity=".16"') + line('M' + curve.map(q => q.map(f).join(' ')).join('L'), BLUE, 1.6);
  one += plate(184, load[0], R, load[1]) + `<circle cx="214" cy="172" r="12" fill="none" stroke="#fff" stroke-width="4"/><circle cx="214" cy="172" r="12" fill="none" stroke="${BLUE}" stroke-width="4" stroke-dasharray="45.2 75.4" stroke-linecap="round" transform="rotate(-90 214 172)"/>` + text(240, 167, '60%', 15, INK, B) + text(240, 187, L.memory, 11.5, DIM);
  one += plate(P, host[0], R, host[1]) + at(36, 230, line('M-5 -9H5V3H-5zM0 3V8M-8 8H8', BLUE, 1.5) + line('M-2 -5H2M-2 -2H2', BLUE, 1.2)) + text(54, 234.5, 'IP', 12, DIM) + text(126, 235, '192.0.2.46', 14, INK, `${B} ${MID}`) + at(188, 230, line('M-2 -5H4V3H-2zM-2 -2H-5V6H1V3', DIM, 1.2)) + rr(204, 220, 1, 20, 0, '#000', 'opacity=".18"') + text(213, 234.5, '↓', 12, BLUE) + text(225, 234.5, '85 KB/s', 12) + text(279, 234.5, '↑', 12, BLUE) + text(291, 234.5, '12 KB/s', 12);
  one += seen(rr(P, look[0], 336, 42, 7, '#fff', 'opacity=".55"'), ALL, [[SLIDE - .5, SLIDE + .6]], 0, .2) + plate(P, look[0], R, look[1]) + at(36, 281, line('M7 -8L-1 0M-1 0q-4 0 -4 4q0 3 -3 3q9 3 10 -4z', BLUE, 1.5)) + text(54, 286, L.look, 13.5) + text(318, 285.5, L.now, 12, DIM, END) + at(330, 281, line('M-2 -4L2 0L-2 4', DIM, 1.4));
  // the second page
  let two = plate(P, 12, 44, 44) + at(28, 28, line('M2 -4L-2 0L2 4')) + text(53, 33, L.look, 14.5, INK, B);
  const small = t => Math.max(50, wide(t, 13) + 26), sv = R - small(L.save), un = sv - 8 - small(L.undo);
  two += seen(plate(un, 13, sv - 8, 43) + text((un + sv - 8) / 2, 33, L.undo, 13, INK, `${B} ${MID}`) + rr(sv, 13, R - sv, 30, 7, BLUE) + text((sv + R) / 2, 33, L.save, 13, '#fff', `${B} ${MID}`), ALL, [[PICK + .1, KEEP + .1]], 0, .15);
  [L.layout, L.glass].forEach(([name, a, b], n) => {
    const t = 52 + n * 81;
    two += text(14, t + 13, name, 11.5, DIM);
    [a, b].forEach((what, k) => {
      const l = P + k * 172, y = t + 19, on = k == 1, c = on ? BLUE : '#969ea8';
      two += plate(l, y, l + 164, y + 54, on ? `stroke="${BLUE}" stroke-width="2"` : undefined);
      const bar = (u, v, r) => rr(l + 22 + 120 * u, y + 12, 120 * (v - u), 10, r, c);
      two += n == 0 ? (on ? bar(0, .2, 3.5) + bar(.27, .73, 3.5) + bar(.8, 1, 3.5) : bar(0, 1, 0)) : rr(l + 22, y + 11, 120, 12, 6, c, on ? 'opacity=".5"' : '');
      two += text(l + 82, y + 42, what, 12, on ? INK : DIM, `${MID} ${on ? B : ''}`);
    });
  });
  two += plate(P, 214, R, 409);
  const mid = n => 214 + n * 39 + 19.5;
  let spot; // where the pointer goes on this page
  [L.lines[0], L.lines[1], L.lines[2], L.lines[3]].forEach(([name, ...all], n) => {
    const y = mid(n + 1), ws = all.map(t => wide(t, 12.5) + 20), l = k => 339 - ws.slice(k).reduce((a, b) => a + b, 0);
    const chip = k => rr(l(k), y - 13.5, ws[k], 27, 6, BLUE) + text(l(k) + ws[k] / 2, y + 4.5, all[k], 12.5, '#fff', MID);
    two += text(24, y + 5, name, 13.5) + all.map((t, k) => text(l(k) + ws[k] / 2, y + 4.5, t, 12.5, DIM, MID)).join('');
    if (n != 2) { two += chip(0); return; }
    spot = [l(1) + ws[1] - 9, y + 7];
    two += seen(chip(0), ALL, [[0, PICK], [ALL - .6, ALL]], 1, .1) + seen(chip(1), ALL, [[PICK, ALL - .7]], 0, .1);
  });
  // the colour of the glass comes first, as in LINES
  two += text(24, mid(0) + 5, L.color[0], 13.5) + text(24 + wide(L.color[0], 13.5) + 8, mid(0) + 4.5, L.color[1], 11.5, DIM);
  ['', '#6b63d6', '#16a394', '#1c7be0', '#de8b1c', '#e0527d', '#808080'].forEach((c, k) => { const x = 339 - 24 * (7 - k) + 12; two += c ? `<circle cx="${x}" cy="${mid(0)}" r="7" fill="${c}"/>` : `<circle cx="${x}" cy="${mid(0)}" r="6.3" fill="none" stroke="#969ea8" stroke-width="1.5"/><circle cx="${x}" cy="${mid(0)}" r="10" fill="none" stroke="${BLUE}" stroke-width="2"/>`; });
  for (let n = 1; n < 5; n++) two += rr(24, 213.5 + n * 39, 315, 1, 0, '#000', 'opacity=".08"');
  two += plate(P, 417, R, 455) + text(24, 441, L.more[0], 13.5) + text(314, 440.5, L.more[1], 12, DIM, END) + at(329, 436, line('M-1 -4H-5V5H4V1M1 -5H5V-1M5 -5L-.5 .5', DIM, 1.2));

  // their heads stay with the upper edge, which rises meanwhile
  const slides = (body, a, b) => { const [p, q] = [`transform:translate(${a}px,${rest}px)`, `transform:translate(${b}px,0px)`]; return moves(body, ALL, [[0, p], [SLIDE, p], [SLIDE + .5, q], [ALL - .5, q], [ALL - .4, p], [ALL, p]]); };
  const ground = moves(rr(0, 0, W, HIGH + 40, 12, '#eef0f4', 'stroke="#fff" stroke-width="1.5"'), ALL, [[0, `transform:translateY(${rest}px)`], [SLIDE, `transform:translateY(${rest}px)`], [SLIDE + .5, 'transform:translateY(0px)'], [ALL - .5, 'transform:translateY(0px)'], [ALL - .4, `transform:translateY(${rest}px)`], [ALL, `transform:translateY(${rest}px)`]]);
  const cx = CX - W / 2, cy = BAR - 6 - HIGH;
  const shut = `opacity:0;transform:translate(0px,26px)`, open = 'opacity:1;transform:translate(0px,0px)';
  const card = `<g transform="translate(${cx} ${cy})">${moves(`<g clip-path="url(#card)">${ground}${slides(one, 0, -W)}${slides(two, W, 0)}</g>`, ALL, [[0, shut], [OPEN, shut], [OPEN + .3, open], [SHUT, open], [SHUT + .25, shut], [ALL, shut]], open)}</g>`;

  // the taskbar, split and of milky glass
  const m = BAR + 24, parts = [[8, 116], [246, 330], [CX - 20, 40], [716, 176]];
  const icons = [['#f7b731', 'M-7 -4h4l2 2h8v7h-14z'], ['#2d8cf0', ''], ['#3867d6', 'M-7 -4.5h14v9h-14z'], ['#20bf6b', 'M-6.5 -5h13v8h-7l-3.5 3v-3h-2.5z'], ['#3a3f4b', '']];
  let bar = parts.map(([a, w]) => rr(a, BAR + 4, w, 40, 12, 'url(#milk)', 'stroke="#fff" stroke-opacity=".8" stroke-width="1.4"')).join('');
  bar += `<circle cx="33" cy="${m - 5}" r="6.5" fill="#ffb52e"/><path d="M19 ${m + 8}a5 5 0 0 1 1 -10a7 7 0 0 1 13 -1a5.5 5.5 0 0 1 1 11z" fill="#eef4fb" stroke="#b9c7d8" stroke-width=".6"/>` + text(52, m - 3, '15°C', 11) + text(52, m + 12, L.cloudy, 11);
  bar += [[-10, -10], [.8, -10], [-10, .8], [.8, .8]].map(([a, b]) => rr(272 + a, m + b, 9.2, 9.2, 1.4, '#1f8fe8')).join('') + `<circle cx="313" cy="${m - 2}" r="7" fill="#dff0ff" stroke="#4a5564" stroke-width="2.4"/><path d="M318.500 ${m + 3.5}l6 6" stroke="#4a5564" stroke-width="3.4" stroke-linecap="round"/>`;
  icons.forEach(([c, sign], i) => { const x = 364 + i * 45; bar += at(x, m - 1, rr(-12, -12, 24, 24, 5.5, c) + (sign ? `<path d="${sign}" fill="#fff"/>` : i == 1 ? '<circle r="6.5" fill="none" stroke="#fff" stroke-width="2"/><path d="M-6.500 0h13M0 -6.500c4 4 4 9 0 13c-4 -4 -4 -9 0 -13" fill="none" stroke="#fff" stroke-width="1.500"/>' : line('M-6 -4l4 4l-4 4M1 4.5h5', '#fff', 2))) + (i == 1 ? rr(x - 8, BAR + 38, 16, 2.8, 1.4, BLUE) : rr(x - 3, BAR + 38, 6, 2.6, 1.3, '#5d636d', 'opacity=".6"')); });
  bar += `<g fill="none" stroke="${INK}" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M734 ${m + 2}l5 -5l5 5"/><path d="M762 ${m - 1}a10 10 0 0 1 14 0M765 ${m + 2.5}a6 6 0 0 1 8 0"/><path d="M793 ${m - 2}h3l4 -4v12l-4 -4h-3zM804 ${m - 3}a5 5 0 0 1 0 6"/></g><circle cx="769" cy="${m + 5.5}" r="1.4" fill="${INK}"/>` + text(880, m - 3, '14:08', 11, INK, END) + text(880, m + 12, '2026/12/25', 11, INK, END);
  bar += at(CX - 14, m - 14, `<g transform="scale(.875)">${house({ m: .6 })}</g>`);
  // Christmas on it
  const snow = (a, w, y, deep) => { const n = Math.max(2, Math.round(w / 13)), d = w / n; let o = `M${a} ${y + 1}q0 ${-deep} ${f(d * .5)} ${-deep}H${f(a + w - d * .5)}q${f(d * .5)} 0 ${f(d * .5)} ${deep}`; for (let i = n; i > 0; i--) o += `q${f(-d / 2)} ${f(deep * (i % 3 ? 1.1 : 1.9))} ${f(-d)} 0`; return `<path d="${o}z" fill="#fff"/>`; };
  const feast = parts.map(([a, w]) => snow(a + 6, w - 12, BAR + 5, 3.4)).join('') + icons.map((_, i) => i == 1 ? '' : snow(352 + i * 45, 24, m - 12.5, 3.6)).join('') + `<g transform="translate(267 ${BAR + 8}) rotate(-14)"><path d="M-9 0C-7 -9 -1 -14 9 -11C5 -8 7 -4 9 0z" fill="#d8262c"/><rect x="-11" y="-2.5" width="22" height="5.5" rx="2.7" fill="#fff"/><circle cx="10" cy="-10.5" r="3.2" fill="#fff"/></g>`;
  bar += seen(feast, ALL, [[PICK + .1, ALL - .7]], 0, .5);

  // the pointer, and a ring where it clicks
  const to2 = (x, y) => [cx + x, cy + y];
  const way = [[0, 470, 420], [.3, 470, 420], [OPEN - .2, CX + 11, m + 9], [OPEN + 1.4, CX + 11, m + 9], [SLIDE - .4, ...to2(150, rest + 283)], [SLIDE + 1.2, ...to2(150, rest + 283)], [PICK - .3, ...to2(...spot)], [PICK + 1, ...to2(...spot)], [KEEP - .3, ...to2(R - 10, 36)], [KEEP + 1, ...to2(R - 10, 36)], [SHUT - .3, 400, 330], [ALL - .8, 400, 330], [ALL, 470, 420]];
  const move = way.map(([t, x, y]) => [t, `transform:translate(${f(x)}px,${f(y)}px)`]);
  const rings = [[OPEN, CX + 11, m + 9], [SLIDE, ...to2(150, rest + 283)], [PICK, ...to2(...spot)], [KEEP, ...to2(R - 10, 36)], [SHUT, 400, 330]].map(([t, x, y]) => click(ALL, t, x, y)).join('');
  const pointer = rings + seen(moves(hand, ALL, move), ALL, [[0, ALL]], 0);

  // what is being done, at the left
  const when = [[0, OPEN + 2.4], [OPEN + 2.5, SLIDE + 1.6], [SLIDE + 1.7, SHUT + .4]];
  const steps = L.steps.map(([a, b], i) => {
    const y = 66 + i * 92, one = (c, o) => `<circle cx="50" cy="${y}" r="16" fill="${c}"/>` + text(50, y + 5.5, i + 1, 15, o, `${B} ${MID}`);
    const words = text(78, y - 1, a, 18, '#fff', B) + text(78, y + 21, b, 13.5, '#fff', 'opacity=".9"');
    return `<g opacity=".45">${one('#fff', '#5a3348')}${words}</g>` + seen(one('#fff', BLUE) + words, ALL, [when[i]], 1, .3);
  }).join('');
  const wall = `<rect width="900" height="${H}" fill="url(#sky)"/><path d="M0 ${H - 170}C90 ${H - 220} 150 ${H - 150} 250 ${H - 190}S420 ${H - 230} 520 ${H - 170}S700 ${H - 140} 900 ${H - 210}V${H}H0z" fill="#b65a3c"/><path d="M0 ${H - 100}C120 ${H - 140} 200 ${H - 80} 330 ${H - 116}S560 ${H - 130} 640 ${H - 96}S800 ${H - 120} 900 ${H - 100}V${H}H0z" fill="#6d2f3c"/>`;
  defs = SEA + `<linearGradient id="sky" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#4c6796"/><stop offset=".5" stop-color="#b98280"/><stop offset="1" stop-color="#7a4b63"/></linearGradient><linearGradient id="milk" gradientUnits="userSpaceOnUse" x1="0" y1="0" x2="900" y2="0"><stop offset="0" stop-color="#d9c8cd"/><stop offset=".5" stop-color="#dccbcc"/><stop offset="1" stop-color="#d6c5cc"/></linearGradient><linearGradient id="cover" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#ff5fa2"/><stop offset="1" stop-color="#5b4bd6"/></linearGradient><clipPath id="card"><rect x="-1" y="-1" width="${W + 2}" height="${HIGH + 1}" rx="12"/></clipPath><clipPath id="screen"><rect width="900" height="${H}" rx="10"/></clipPath>`;
  fs.writeFileSync(path.join(to, `island-card.${lang}.svg`), page(948, H + 48, L.steps.map(s => s[0]).join(', '), defs, `<g transform="translate(24 24)"><g clip-path="url(#screen)">${wall}${steps}${bar}${card}${pointer}</g></g>`));
}
