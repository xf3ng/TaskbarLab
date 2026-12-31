// Draws the moving pictures of captures and pins for the README in every language: node tools/capture.js docs
// The tools have the numbers of src/snap/parts.rs and mark.rs.
const fs = require('fs'), path = require('path');
const { INK, DIM, BLUE, B, MID, END, f, text, rr, poly, wide, begin, moves, seen, page, hand, click } = require('./moving.js');
const to = process.argv[2] || 'docs';
const TEXT = {
  'zh-Hans': {
    steps: [['按 F1，画面定住', '指到窗口会自动框住'], ['拖动选一块', '圆点和方向键可以微调'], ['点“标注”画重点', '六种笔，四种颜色'], ['点“贴图”留在屏幕上', '拖动、滚轮缩放、双击关闭']],
    tools: ['复制', '贴图', '取字', '标注', '另存', '取消'], hover: '照片 · 单击选中', doc: '巡检记录', head: '灯塔巡检记录', photo: '照片',
    tiles: [['荧光笔和文字', '还有方框、箭头、画笔'], ['马赛克', '遮住的内容无法还原'], ['贴图可以变透明', '按住 Ctrl 滚动滚轮'], ['取字', '图里的文字进剪贴板'], ['核对', '数字标黄，可以直接改'], ['最近 6 张', '停一下看大图，点一下再复制']],
    plan: '周五 18:00 前交表', here: '看这里', phone: '电话', opacity: '不透明度', code: ['备份失败，请重试', '错误代码 0x80070035'], copied: '已复制 22 字', check: '核对', words: '认出的文字', again: '已复制' },
  'zh-Hant': {
    steps: [['按 F1，畫面定住', '指到視窗會自動框住'], ['拖曳選一塊', '圓點和方向鍵可以微調'], ['點「標註」畫重點', '六種筆，四種顏色'], ['點「貼圖」留在螢幕上', '拖曳、滾輪縮放、按兩下關閉']],
    tools: ['複製', '貼圖', '取字', '標註', '另存', '取消'], hover: '相片 · 按一下選取', doc: '巡檢記錄', head: '燈塔巡檢記錄', photo: '相片',
    tiles: [['螢光筆和文字', '還有方框、箭頭、畫筆'], ['馬賽克', '遮住的內容無法還原'], ['貼圖可以變透明', '按住 Ctrl 滾動滾輪'], ['取字', '圖裡的文字進剪貼簿'], ['核對', '數字標黃，可以直接改'], ['最近 6 張', '停一下看大圖，點一下再複製']],
    plan: '週五 18:00 前交表', here: '看這裡', phone: '電話', opacity: '不透明度', code: ['備份失敗，請重試', '錯誤代碼 0x80070035'], copied: '已複製 22 字', check: '核對', words: '認出的文字', again: '已複製' },
  en: {
    steps: [['F1 freezes the screen', 'windows are outlined'], ['Drag over a part', 'adjust with knobs or arrows'], ['“Draw” to point it out', 'six tools, four colours'], ['“Pin” keeps it in view', 'drag, wheel, double-click']],
    tools: ['Copy', 'Pin', 'Text', 'Draw', 'Save', 'Cancel'], hover: 'Photos · click to choose', doc: 'Inspection', head: 'Lighthouse inspection', photo: 'Photos',
    tiles: [['Highlighter and text', 'and box, arrow and pen'], ['Mosaic', 'what is below cannot be read back'], ['Pins can be seen through', 'Ctrl and the wheel'], ['Text', 'words go to the clipboard'], ['Check', 'numbers are marked, words can be changed'], ['The last 6', 'rest to see it larger, click to copy']],
    plan: 'Due Friday, 18:00', here: 'Look here', phone: 'Phone', opacity: 'Opacity', code: ['Backup failed', 'Error 0x80070035'], copied: '27 copied', check: 'Check', words: 'The words', again: 'Copied' },
};
const MARK = '#2f8ff0', RED = '#e5342b';
const line = (d, c = INK, w = 1.5) => `<path d="${d}" fill="none" stroke="${c}" stroke-width="${w}" stroke-linecap="round" stroke-linejoin="round"/>`;
const at = (x, y, s) => `<g transform="translate(${f(x)} ${f(y)})">${s}</g>`;
const chip = (x, y, s, w = wide(s, 12) + 22) => rr(x, y, w, 24, 6, '#1b1c1f', 'fill-opacity=".88"') + text(x + w / 2, y + 16.5, s, 12, '#fff', MID);
const go = (x, y, k = 1) => `transform:translate(${f(x)}px,${f(y)}px)${k == 1 ? '' : ` scale(${k})`}`;
// a stroke that is drawn from its beginning to its end; `long` is at least its length
const drawn = (d, c, w, long, all, a, b, more = '') => moves(`<path d="${d}" fill="none" stroke="${c}" stroke-width="${w}" stroke-dasharray="${long} ${long}" ${more}/>`, all, [[0, `stroke-dashoffset:${long}`], [a, `stroke-dashoffset:${long}`], [b, 'stroke-dashoffset:0'], [all, 'stroke-dashoffset:0']], 'stroke-dashoffset:0');
const SIGNS = [ // of the tools
  c => line('M-2 -6H5V2H-2zM-2 -3H-5V6H2V2', c, 1.4), c => line('M2 -7L7 -2L3.5 -1L.5 5L-5 -.5L1 -3.5zM-2.5 2.5L-7 7', c, 1.4), c => text(-8, 5, 'A', 13, c) + text(0, 5, 'A', 10, c),
  c => line('M-6 6L-5 2L4 -7L7 -4L-2 5zM2 -5L5 -2', c, 1.4), c => line('M-6 -6H4L6 -4V6H-6zM-3 -6V-2H3V-6M-3 6V1H3V6', c, 1.4), c => line('M-5 -5L5 5M5 -5L-5 5', c, 1.4)];
const photo = (w, h) => rr(0, 0, w, h, 0, 'url(#dusk)') + `<circle cx="${w * .74}" cy="${h * .46}" r="${h * .09}" fill="#ffe3b0"/><rect y="${h * .66}" width="${w}" height="${h * .34}" fill="#264f7d"/><path d="M0 ${h * .75}Q${w * .28} ${h * .48} ${w * .7} ${h}H0z" fill="#25453f"/>` + at(w * .25, h * .6, `<g transform="scale(${f(h / 210)})">` + poly([[-10, -60], [10, -60], [13, 6], [-13, 6]], '#fff') + poly([[-11.200, -34], [11.200, -34], [12.200, -16], [-12.200, -16]], '#ef4d4d') + rr(-8, -72, 16, 12, 0, '#ffc53d') + poly([[-11, -72], [0, -84], [11, -72]], '#ef4d4d') + '</g>');
const DUSK = `<linearGradient id="dusk" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#2f4a86"/><stop offset=".66" stop-color="#f0a184"/></linearGradient>`;

for (const [lang, L] of Object.entries(TEXT)) {
  // ---------------------------------------------------------------- 1: from the screen to a pin
  begin();
  const ALL = 19, W = 900, H = 440;
  const [FREEZE, OVER, AWAY, DRAG, SET, DRAW, BOX, KIND, ARROW, PIN, PULL, WHEEL, SHUT] = [1.2, 1.8, 3.2, 4.2, 5.7, 6.8, 7.8, 9.2, 10, 11.6, 12.6, 14.2, 17.2];
  const S = [56, 124, 380, 172], P = [530, 56, 330, 232];
  const chart = (x, y) => { // 380 x 172, white
    let o = rr(x, y, 380, 172, 0, '#fff');
    for (let i = 0; i < 4; i++) o += rr(x + 20, y + 26 + i * 42, 340, 1, 0, '#dfe3e9');
    [52, 82, 68, 102, 88].forEach((h, i) => { o += rr(x + 40 + i * 54, y + 153 - h, 30, h, 3, '#abcdf5'); });
    return o + rr(x + 310, y + 33, 30, 120, 3, MARK);
  };
  const shaft = 'M206 112L286 62', head = 'M268 62.500L287.500 61L279 78.500';
  const bar = (x, y, w, s) => rr(x, y, w, 30, 0, '#f0f2f6') + text(x + 12, y + 19.5, s, 11.5, '#4b5059') + line(`M${x + w - 74} ${y + 15}h8M${x + w - 48} ${y + 11}h8v8h-8zM${x + w - 22} ${y + 11}l8 8m0 -8l-8 8`, '#4b5059', 1);
  let desk = `<rect width="${W}" height="${H}" fill="url(#sky)"/>`;
  desk += rr(36, 28, 420, 384, 8, '#fff') + `<g clip-path="url(#doc)">${bar(36, 28, 420, L.doc)}</g>` + text(62, 86, L.head, 17, INK, B) + rr(62, 100, 340, 7, 3.5, '#e4e7ec') + chart(S[0], S[1]) + [316, 336, 356, 376].map((y, i) => rr(62, y, [350, 366, 320, 210][i], 7, 3.5, '#e4e7ec')).join('');
  desk += `<g clip-path="url(#pic)">${rr(P[0], P[1], P[2], P[3], 0, '#fff')}${bar(P[0], P[1], P[2], L.photo)}${at(P[0], P[1] + 30, photo(P[2], P[3] - 30))}</g>`;
  // what is not chosen is dark. The four around a hole lie in one group, so where two meet it is no darker
  const dark = s => `<g opacity=".46">${s}</g>`, K = (x, y, w, h) => rr(x, y, w, h, 0, '#000');
  const around = ([x, y, w, h]) => K(0, 0, W, y) + K(0, y - 1, x, H) + K(x + w, y - 1, W, H) + K(x - 1, y + h, w + 2, H); // one pixel over each other, or a line is seen between them
  const cut = (body, a, b, still = 0) => seen(body, ALL, [[a, b]], still, .01);
  const grow = s => [[0, s(.03)], [DRAG, s(.03)], [SET - .2, s(1)], [ALL, s(1)]];
  const [sx, sy, sw, sh] = S;
  let o = cut(dark(K(0, 0, W, H)), FREEZE, OVER) + cut(dark(around(P)), OVER, AWAY) + cut(dark(K(0, 0, W, H)), AWAY, DRAG);
  o += cut(dark(K(0, 0, W, sy) + K(0, sy - 1, sx, H) + moves(K(sx, sy - 1, W, H), ALL, grow(k => go(sw * k, 0)), go(sw, 0)) + moves(K(sx - 1, sy, W, H), ALL, grow(k => go(0, sh * k)), go(0, sh))), DRAG, PIN, 1);
  o += cut(`<rect x="${P[0] - 2}" y="${P[1] - 2}" width="${P[2] + 4}" height="${P[3] + 4}" rx="9" fill="none" stroke="${MARK}" stroke-width="4"/>` + chip(P[0], P[1] - 32, L.hover), OVER, AWAY);
  // the line around it, and how large it is
  o += cut(at(sx, sy, moves(`<rect width="${sw}" height="${sh}" fill="none" stroke="${MARK}" stroke-width="2.5" vector-effect="non-scaling-stroke"/>`, ALL, grow(k => `transform:scale(${k})`), 'transform:scale(1)')), DRAG, PIN, 1);
  o += [[DRAG, DRAG + .6, '96 × 44'], [DRAG + .6, DRAG + 1.05, '248 × 112'], [DRAG + 1.05, PIN, '380 × 172']].map(([a, b, s], i) => cut(chip(sx, sy - 32, s), a, b, i == 2 ? 1 : 0)).join('');
  // the marks are drawn
  const [bx, by] = [298, 22];
  o += cut(at(sx, sy, at(bx, by, moves(`<rect width="54" height="138" rx="2" fill="none" stroke="${RED}" stroke-width="4" vector-effect="non-scaling-stroke"/>`, ALL, [[0, 'transform:scale(.03)'], [BOX, 'transform:scale(.03)'], [BOX + .7, 'transform:scale(1)'], [ALL, 'transform:scale(1)']], 'transform:scale(1)'))), BOX, PIN, 1);
  o += cut(at(sx, sy, drawn(shaft, RED, 4, 96, ALL, ARROW, ARROW + .5, 'stroke-linecap="round"')), ARROW, PIN, 1) + cut(at(sx, sy, line(head, RED, 4)), ARROW + .4, PIN, 1);
  o += seen([[0, 0], [.5, 0], [1, 0], [0, .5], [1, .5], [0, 1], [.5, 1], [1, 1]].map(([u, v]) => `<circle cx="${sx + sw * u}" cy="${sy + sh * v}" r="5" fill="#fff" stroke="${MARK}" stroke-width="2"/>`).join(''), ALL, [[SET, DRAW]], 0, .1);
  // the two rows
  const place = [], ty = sy + sh + 10;
  let x = 5, tools = '';
  L.tools.forEach((name, i) => {
    if (i == 5) { x += 9; tools += rr(sx + x - 6, ty + 12, 1, 20, 0, '#000', 'opacity=".14"'); }
    const w = wide(name, 13) + 44, c = i == 0 ? '#fff' : INK, l = x + (w - wide(name, 13) - 22) / 2;
    if (i == 0) tools += rr(sx + x, ty + 5, w, 34, 7, BLUE);
    if (i == 3) tools += seen(rr(sx + x, ty + 5, w, 34, 7, '#000', 'opacity=".12"'), ALL, [[DRAW, PIN]], 1, .05);
    tools += at(sx + l + 8, ty + 22, SIGNS[i](c)) + text(sx + l + 22, ty + 26.7, name, 13, c, B);
    place.push(sx + x + w * .72);
    x += w + 2;
  });
  const shell = (y, w) => rr(sx + .5, y + .5, w - 1, 43, 10, '#f7f8fa', 'stroke="#000" stroke-opacity=".14"');
  o += cut(shell(ty, x + 3) + tools, SET, PIN, 1);
  const my = ty + 50, kinds = [c => `<rect x="-8" y="-6.5" width="16" height="13" rx="2" fill="none" stroke="${c}" stroke-width="1.5"/>`, c => line('M-6 6L6 -6M-1 -6H6V1', c), c => line('M-7.5 4.5C-5 -3 -2 -6 -.7 -3.6C-.500 0 -3 4 -.2 3.800C2 2 4 -1 4.400 .2C4 2 4.500 5 7.500 3', c), c => line('M-3 1.500L4 -6.500L7 -3.500L-.5 4zM-3 1.500L-3.500 4L-6 6.500L-2 6L-.5 4', c), c => line('M-6 -3.500V-6H6V-3.500M0 -6V6.500M-2.500 6.500H2.500', c), c => `<rect x="-7.500" y="-7.500" width="15" height="15" rx="1.500" fill="none" stroke="${c}" stroke-width="1.500"/><path d="M-6 -6h6v6h-6zM0 0h6v6h-6z" fill="${c}"/>`];
  let more = '', mx = 5; const spots = [];
  kinds.forEach((k, i) => {
    const c = sx + mx + 18, on = rr(sx + mx, my + 5, 36, 34, 7, BLUE, 'fill-opacity=".14"') + rr(sx + mx + .75, my + 5.75, 34.5, 32.5, 6.5, 'none', `stroke="${BLUE}" stroke-width="1.5"`) + at(c, my + 22, k(BLUE));
    more += at(c, my + 22, k(INK));
    if (i < 2) more += cut(rr(sx + mx, my + 5, 36, 34, 7, '#f7f8fa') + on, i ? KIND : DRAW, i ? PIN : KIND, i ? 1 : 0);
    spots.push(c + 7); mx += 38;
  });
  mx += 9; more += rr(sx + mx - 6, my + 12, 1, 20, 0, '#000', 'opacity=".14"');
  [RED, '#ffd400', '#17a34a', '#1b1c1f'].forEach((c, i) => { more += (i ? '' : `<circle cx="${sx + mx + 15}" cy="${my + 22}" r="11" fill="none" stroke="${INK}" stroke-width="2"/>`) + `<circle cx="${sx + mx + 15}" cy="${my + 22}" r="8" fill="${c}"/>`; mx += 32; });
  mx += 9; more += rr(sx + mx - 6, my + 12, 1, 20, 0, '#000', 'opacity=".14"') + at(sx + mx + 18, my + 22, line('M-3 -7L-7 -3L-3 1M-7 -3H2a4.500 4.500 0 0 1 0 9H-3')); mx += 38;
  o += cut(shell(my, mx + 3) + more, DRAW, PIN, 1);
  // the pin
  const [dx, dy] = [424, 100], big = 1.12;
  const stuck = rr(-2, -1, sw + 4, sh + 5, 3, '#000', 'opacity=".22"') + chart(0, 0) + `<rect x="${bx}" y="${by}" width="54" height="138" rx="2" fill="none" stroke="${RED}" stroke-width="4"/>` + line(shaft, RED, 4) + line(head, RED, 4) + `<rect x="-.5" y="-.5" width="${sw + 1}" height="${sh + 1}" fill="none" stroke="#000" stroke-opacity=".3"/>`;
  const sized = at(sw / 2, sh / 2, moves(at(-sw / 2, -sh / 2, stuck), ALL, [[0, 'transform:scale(1)'], [WHEEL, 'transform:scale(1)'], [WHEEL + .9, `transform:scale(${big})`], [ALL, `transform:scale(${big})`]]));
  o += seen(moves(sized, ALL, [[0, go(sx, sy)], [PULL, go(sx, sy)], [PULL + 1.2, go(sx + dx, sy + dy)], [ALL, go(sx + dx, sy + dy)]]), ALL, [[PIN, SHUT + .1]], 0, .12);
  // the key
  const key = rr(0, 4, 62, 50, 9, '#a9b0bb') + rr(0, 0, 62, 48, 9, '#fff') + text(31, 31, 'F1', 19, INK, `${B} ${MID}`), kx = 664, ky = 336;
  o += seen(at(kx, ky, moves(key, ALL, [[0, go(0, 0)], [.8, go(0, 0)], [.95, go(0, 4)], [1.2, go(0, 4)], [1.35, go(0, 0)], [ALL, go(0, 0)]])), ALL, [[.2, 2.6]], 0, .25);
  // the pointer
  const hold = [sx + 150, sy + 60], way = [[0, 480, 380], [FREEZE, 480, 380], [OVER - .1, 700, 200], [AWAY - .3, 716, 206], [DRAG - .2, sx, sy], [DRAG, sx, sy], [SET - .2, sx + sw, sy + sh], [SET + .2, sx + sw, sy + sh], [DRAW - .3, place[3], ty + 26], [DRAW + .2, place[3], ty + 26], [BOX - .2, sx + bx, sy + by], [BOX, sx + bx, sy + by], [BOX + .7, sx + bx + 54, sy + by + 138], [KIND - .2, spots[1], my + 26], [KIND + .1, spots[1], my + 26], [ARROW - .2, sx + 206, sy + 112], [ARROW, sx + 206, sy + 112], [ARROW + .5, sx + 287, sy + 62], [ARROW + .7, sx + 287, sy + 62], [PIN - .3, place[1], ty + 26], [PIN + .2, place[1], ty + 26], [PULL - .2, ...hold], [PULL, ...hold], [PULL + 1.2, hold[0] + dx, hold[1] + dy], [SHUT + .4, hold[0] + dx, hold[1] + dy], [ALL, 480, 380]];
  o += [[DRAW - .1, place[3], ty + 26], [KIND - .05, spots[1], my + 26], [PIN - .1, place[1], ty + 26], [SHUT - .25, hold[0] + dx, hold[1] + dy], [SHUT, hold[0] + dx, hold[1] + dy]].map(q => click(ALL, ...q)).join('');
  // while it chooses and draws it is a cross
  const cross = line('M-11 0H11M0 -11V11', '#fff', 4) + line('M-11 0H11M0 -11V11', INK, 1.5), crossed = [[AWAY, SET + .1], [BOX - .4, BOX + .8], [ARROW - .4, ARROW + .6]];
  const plain = [[0, AWAY], [SET + .1, BOX - .4], [BOX + .8, ARROW - .4], [ARROW + .6, ALL]];
  const travels = s => moves(s, ALL, way.map(([t, a, b]) => [t, go(a, b)]));
  o += travels(seen(cross, ALL, crossed, 0, .01) + seen(hand, ALL, plain, 0, .01));
  // what is being done, above it
  const when = [[0, AWAY], [AWAY, DRAW - .5], [DRAW - .5, PIN - .4], [PIN - .4, ALL - .6]];
  const steps = L.steps.map(([a, b], i) => {
    const l = i * 228, words = c => text(l + 36, 15, a, lang == 'en' ? 14 : 15, c, B) + text(l + 36, 35, b, 12.5, DIM);
    return `<g opacity=".4"><circle cx="${l + 13}" cy="17" r="13" fill="#9aa1ac"/>${text(l + 13, 22, i + 1, 13, '#fff', `${B} ${MID}`)}${words(INK)}</g>` + seen(`<circle cx="${l + 13}" cy="17" r="13" fill="${BLUE}"/>${text(l + 13, 22, i + 1, 13, '#fff', `${B} ${MID}`)}${words(INK)}`, ALL, [when[i]], 1, .2);
  }).join('');
  let defs = DUSK + `<linearGradient id="sky" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#5b78a8"/><stop offset=".5" stop-color="#c99a8a"/><stop offset="1" stop-color="#7a4b63"/></linearGradient><clipPath id="screen"><rect width="${W}" height="${H}" rx="10"/></clipPath><clipPath id="doc"><path d="M36 58V36a8 8 0 0 1 8 -8H448a8 8 0 0 1 8 8V58z"/></clipPath><clipPath id="pic"><rect x="${P[0]}" y="${P[1]}" width="${P[2]}" height="${P[3]}" rx="8"/></clipPath>`;
  fs.mkdirSync(to, { recursive: true });
  fs.writeFileSync(path.join(to, `capture.${lang}.svg`), page(948, H + 104, L.steps.map(s => s[0]).join(', '), defs, at(24, 24, steps) + at(24, 80, `<g clip-path="url(#screen)">${desk}${o}</g>`)));

  // ---------------------------------------------------------------- 2: what else there is
  begin();
  const A = 8, body = [], PW = 272, PH = 108;
  const tell = (k, picture) => {
    const [title, note] = L.tiles[k];
    body.push(at(24 + k % 3 * 304, 24 + (k / 3 | 0) * 194, rr(0, 0, 292, 182, 12, '#fff') + at(10, 10, `<g clip-path="url(#tile)">${rr(0, 0, PW, PH, 0, 'url(#soft)')}${picture}</g>`) + text(14, 143, title, 15, INK, B) + text(14, 165, note, lang == 'en' ? 12 : 12.5, DIM)));
  };
  const paper = (x, y, w, h, more = '') => rr(x, y, w, h, 6, '#fff', `stroke="#000" stroke-opacity=".1" ${more}`);
  const later = (s, a, b = A - .4, still = 1) => seen(s, A, [[a, b]], still, .1);
  const follow = (stops, s = hand) => seen(moves(s, A, stops.map(([t, x, y]) => [t, go(x, y)])), A, [[.1, A - .2]], 0, .1);
  { // the highlighter lies below the words, and letters come one by one
    const w = wide(L.plan, 17), l = (PW - w) / 2, letters = [...L.here];
    const lw = wide(L.here, 16), lx = l + w - lw;
    tell(0, paper(16, 12, 240, 84) + later(drawn(`M${f(l - 2)} 40H${f(l + w + 2)}`, '#ffd400', 20, 260, A, .8, 1.9, 'stroke-opacity=".55"'), .8) + text(l, 46, L.plan, 17, INK) + letters.map((c, i) => later(text(lx, 80, letters.slice(0, i + 1).join(''), 16, RED, B), 3.4 + i * .26, i == letters.length - 1 ? A - .4 : 3.4 + (i + 1) * .26 - .1, i == letters.length - 1 ? 1 : 0)).join('')
      + follow([[0, 210, 90], [.7, l - 2, 40], [.8, l - 2, 40], [1.9, l + w + 2, 40], [2.8, lx - 6, 78], [A, lx - 6, 78]]));
  }
  { // blocks over a number, column by column. Their tones are not taken from what is below
    const said = wide(L.phone, 17) + 10, long = 124, w = said + long, l = (PW - w) / 2, from = l + said - 4, n = Math.ceil((l + w + 4 - from) / 11);
    let v = '';
    for (let i = 0; i < n; i++) v += later([0, 1, 2].map(k => rr(from + i * 11, 37 + k * 11, 11.3, 11.3, 0, ['#c3c8d0', '#aab1bc', '#d6dae0', '#b7bdc7', '#9ba3af'][(i * 7 + k * 3 + (i * k) % 4) % 5])).join(''), 1.2 + i * 1.3 / n);
    tell(1, paper(16, 12, 240, 84) + text(l, 59, L.phone, 17) + text(l + said, 59, '138 0013 8000', 17, INK, `textLength="${long}"`) + v + follow([[0, 220, 92], [1, from, 37], [1.2, from, 37], [2.5, from + n * 11, 70], [A, from + n * 11, 70]]));
  }
  { // a pin over words
    const rows = [24, 42, 60, 78].map((y, i) => rr(16, y, [236, 220, 240, 180][i], 8, 4, '#aeb6c2')).join('');
    const pin = rr(0, 0, 128, 80, 3, '#fff') + `<g clip-path="url(#small)">${photo(128, 80)}</g><rect width="128" height="80" rx="3" fill="none" stroke="#000" stroke-opacity=".3"/>`;
    const vals = [[1.2, 100], [1.6, 80], [2, 60], [2.4, 40], [5, 60], [5.4, 80], [5.8, 100]];
    tell(2, rows + at(72, 14, moves(pin, A, [[0, 'opacity:1'], ...vals.map(([t, v]) => [t + .1, `opacity:${v / 100}`]), [A, 'opacity:1']], 'opacity:.6')) + vals.slice(1).map(([t, v], i) => later(chip(136 - (wide(`${L.opacity} ${v}%`, 12) + 22) / 2, 66, `${L.opacity} ${v}%`), t, i == 5 ? 7 : i == 2 ? 4.9 : vals[i + 2][0] - .1, i == 1 ? 1 : 0)).join('') + follow([[0, 232, 88], [.9, 160, 44], [6.8, 160, 44], [A, 232, 88]]));
  }
  const lamp = (x, y, k) => `<g transform="translate(${x} ${y}) scale(${k})">${rr(1.5, 21, 29, 9.5, 3, MARK)}<path d="M1.600 27C6 21 24 21 28.600 27z" fill="#f4d593"/>${poly([[10.2, 12.2], [18.8, 12.2], [20.8, 26], [8.2, 26]], '#fff')}${poly([[9.6, 15.7], [19.4, 15.7], [20, 19.4], [9, 19.4]], '#ef4d4d')}${poly([[9.3, 6.7], [14.5, 1.8], [19.7, 6.7]], '#ef4d4d')}${rr(8.9, 10.9, 11.2, 1.9, 0, '#33415c')}${rr(10.7, 6.2, 7.6, 5, 0, '#58d68d')}<path d="M1.500 26q4.800 -1.600 9.700 0t9.700 0t9.600 0v1.500a3 3 0 0 1 -3 3h-23a3 3 0 0 1 -3 -3z" fill="${MARK}"/></g>`;
  const pill = (x, y, s, button) => { const n = wide(s, 12), bw = button ? wide(button, 12) + 18 : 0, w = 44 + n + (button ? bw + 16 : 10); return rr(x, y, w, 36, 10, '#fff', 'stroke="#000" stroke-opacity=".12"') + lamp(x + 7, y + 5, .8) + text(x + 38, y + 22.5, s, 12, INK, B) + (button ? rr(x + 46 + n, y + 6, bw, 24, 6, '#f1f3f6', 'stroke="#000" stroke-opacity=".2"') + text(x + 46 + n + bw / 2, y + 22.5, button, 12, INK, `${B} ${MID}`) : ''); };
  { // words out of a picture
    const w = Math.max(...L.code.map(s => wide(s, 13))) + 24, l = (PW - w) / 2, pw = 44 + wide(L.copied, 12) + wide(L.check, 12) + 34;
    tell(3, paper(16, 8, 240, 92) + L.code.map((s, i) => text(l + 12, 30 + i * 18, s, 13)).join('') + at(l, 13, moves(`<rect width="${f(w)}" height="42" fill="${MARK}" fill-opacity=".1" stroke="${MARK}" stroke-width="2" vector-effect="non-scaling-stroke"/>`, A, [[0, 'transform:scale(.02);opacity:0'], [.75, 'transform:scale(.02);opacity:0'], [.8, 'transform:scale(.02);opacity:1'], [2, 'transform:scale(1);opacity:1'], [A - .4, 'transform:scale(1);opacity:1'], [A - .2, 'transform:scale(1);opacity:0'], [A, 'transform:scale(.02);opacity:0']], 'transform:scale(1);opacity:1'))
      + later(pill((PW - pw) / 2, 64, L.copied, L.check), 3) + follow([[0, 230, 90], [.7, l, 13], [.8, l, 13], [2, l + w, 55], [A, l + w, 55]], line('M-9 0H9M0 -9V9', INK, 1.5)));
  }
  { // the numbers are marked, and one of them is put right
    const [a, b] = L.code, k = b.lastIndexOf('0x'), start = 28 + wide(b.slice(0, k), 14), n = wide(b.slice(k), 14);
    const said = v => `<text x="${f(start)}" y="80" font-size="14" fill="${INK}" textLength="${f(n)}">${v}</text>`, wrong = b.slice(k).replace('35', '3S');
    tell(4, rr(8, 8, 256, 92, 8, '#f0f4f1', 'stroke="#000" stroke-opacity=".14"') + text(18, 26, L.words, 11.5, DIM) + paper(16, 33, 240, 58) + later(rr(start - 2, 66, n + 4, 19, 0, '#ffe7ad'), .9) + text(28, 57, a, 14) + text(28, 80, b.slice(0, k), 14) + seen(said(wrong), A, [[0, 3.6]], 0, .05) + seen(said(b.slice(k)), A, [[3.65, A]], 1, .05) + later(rr(start + n + 1, 66, 1.6, 19, 0, BLUE), 2.4, 5.4, 0) + follow([[0, 236, 100], [2.2, start + n, 78], [2.6, start + n, 78], [3.2, start + n + 14, 90], [A, start + n + 14, 90]]));
  }
  { // small ones, a large one of the one the pointer is on
    const each = [photo(36, 28), rr(0, 0, 36, 28, 0, '#fff') + [12, 18, 14, 22].map((h, i) => rr(5 + i * 7, 25 - h, 5, h, 1, i == 3 ? MARK : '#abcdf5')).join(''), rr(0, 0, 36, 28, 0, '#fff') + [7, 13, 19].map((y, i) => rr(5, y, [26, 20, 23][i], 3, 1.5, '#aeb6c2')).join(''), rr(0, 0, 36, 28, 0, '#2b2f37') + line('M6 8l4 4l-4 4M13 17h8', '#7ee0a5', 1.6), rr(0, 0, 36, 28, 0, '#ffe7ad') + `<circle cx="18" cy="14" r="7" fill="#e5342b"/>`, rr(0, 0, 36, 28, 0, '#d9ecff') + rr(5, 6, 11, 16, 2, '#3867d6') + rr(20, 6, 11, 7, 2, '#20bf6b') + rr(20, 16, 11, 6, 2, '#f7b731')];
    const cell = i => 16 + i * 41;
    const large = i => at(Math.min(Math.max(cell(i) - 19, 8), 190), 3, rr(-2, -2, 80, 61, 5, '#fff', 'stroke="#000" stroke-opacity=".2"') + `<g transform="scale(2.100)">${each[i]}</g>`);
    const ring = i => `<rect x="${cell(i) - 2.5}" y="67.5" width="41" height="33" rx="5" fill="none" stroke="${BLUE}" stroke-width="2"/>`;
    tell(5, rr(8, 63, 256, 42, 8, '#fff', 'fill-opacity=".75"') + each.map((s, i) => at(cell(i), 70, s)).join('') + later(large(1), 1.1, 2.9, 0) + later(large(0), 3.4, A - .8, 1) + later(ring(0), 4.6, A - .8, 1) + later(pill(120, 14, L.again), 4.7, A - .8, 1)
      + click(A, 4.5, cell(0) + 20, 88) + follow([[0, 250, 100], [1, cell(1) + 20, 88], [2.8, cell(1) + 20, 88], [3.300, cell(0) + 20, 88], [A - .8, cell(0) + 20, 88], [A, 250, 100]]));
  }
  defs = DUSK + `<linearGradient id="soft" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#dfe8f3"/><stop offset="1" stop-color="#f1e6e1"/></linearGradient><clipPath id="tile"><rect width="${PW}" height="${PH}" rx="9"/></clipPath><clipPath id="small"><rect width="128" height="80" rx="3"/></clipPath>`;
  fs.writeFileSync(path.join(to, `capture-more.${lang}.svg`), page(948, 424, L.tiles.map(t => t[0]).join(', '), defs, body.join('\n')));
}
