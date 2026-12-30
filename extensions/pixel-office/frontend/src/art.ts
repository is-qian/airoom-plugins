import type { Palette } from './theme';
import { aisleX } from './walk';
import art from '../../assets/cat.json';

import type { Mood } from '@airoom/roomies-ui';
import { baseHeight, type OfficeLayout, roomWidth, seatColumns, seatRows, type Attendee, type Member, type windowTime } from './office';
export type Reaction = 'heart' | 'fish' | 'sleep';
export type Species = 'owl' | 'cat' | 'fox' | 'otter' | 'rabbit' | 'panda';
type Context = CanvasRenderingContext2D;
const colors: Record<string, string> = art.colors;
const ink = '#302239';

export function species(role: string): Species {
  if (/架构|architect/i.test(role)) return 'owl';
  if (/测试|test|qa/i.test(role)) return 'cat';
  if (/审查|评审|review/i.test(role)) return 'fox';
  if (/设计|design|\bui\b/i.test(role)) return 'rabbit';
  if (/产品|经理|manager|\bpm\b/i.test(role)) return 'panda';
  if (/开发|工程|dev|program|engineer/i.test(role)) return 'otter';
  return 'cat';
}

function brush(c: Context) {
  return (x: number, y: number, w: number, h: number, col: string) => {
    c.fillStyle = col;
    c.fillRect(x, y, w, h);
  };
}

const coats = {
  cat: art.coats[0],
  fox: { a: 'f58643', d: 'c25232', l: 'ffb461' },
  otter: { a: 'bf7953', d: '814843', l: 'f3bb7b' },
  rabbit: art.coats[2],
  panda: { a: 'fff1d4', d: '443650', l: 'fffbec' },
  owl: { a: '9d8dda', d: '695692', l: 'dcc6fd' },
};

export function animal(c: Context, kind: Species, blink = false) {
  const box = brush(c);
  const fur = coats[kind];
  const pal: Record<string, string> = { ...colors, ...fur };
  const round = kind === 'otter' || kind === 'panda';
  if (kind === 'rabbit') {
    for (const x of [4, 14]) {
      box(x, -5, 4, 10, ink);
      box(x + 1, -6, 2, 1, ink);
      box(x + 1, -4, 2, 9, '#fff4e1');
      box(x + 1, -2, 1, 6, '#ffabb2');
    }
  }
  if (round)
    for (const x of [2, 15]) {
      box(x, 2, 5, 6, ink);
      box(x + 1, 1, 3, 1, ink);
      if (kind === 'otter') box(x + 1, 3, 3, 3, '#efab7c');
    }
  art.cat.forEach((row, y) =>
    [...row].forEach((key, x) => {
      if (key === '.' || ((round || kind === 'rabbit') && y < 4)) return;
      if (kind !== 'cat') {
        if (y === 4 && (round || kind === 'rabbit')) key = '#';
        if (y === 5 || y === 6) key = key === '#' ? '#' : 'a';
        if (y >= 7 && y <= 9 && key === 'w' && x !== 14 && x !== 6) key = 'a';
        if (y > 13 && x > 17) return;
      }
      if (blink && y >= 8 && y < 10 && [6, 7, 14, 15].includes(x))
        key = x >= 14 && kind === 'cat' ? 'w' : 'a';
      box(x, y, 1, 1, '#' + pal[key]);
    }),
  );
  if (kind === 'panda' || kind === 'owl') {
    for (const x of [4, 12]) {
      box(x, 7, 6, 5, ink);
      box(x + 1, 6, 4, 7, ink);
      if (kind === 'owl') {
        box(x + 1, 7, 4, 5, '#ffe3a5');
        box(x + 2, 8, 2, 3, ink);
      }
      box(x + 2, blink ? 10 : 8, blink ? 2 : 1, 1, '#fff');
    }
    if (kind === 'owl') {
      box(10, 10, 2, 3, '#ffad3d');
      box(10, 9, 2, 1, '#ffdf6b');
    }
  }
  if (kind === 'fox' || kind === 'otter') {
    box(9, 10, 4, 2, ink);
    box(10, 10, 1, 1, '#94576a');
  }
}

function bubble(c: Context, x: number, y: number, icon: Reaction | Mood, tick: number) {
  if (icon === 'idle') return;
  const box = brush(c);
  const sprite = art[icon];
  y -= tick % 4 < 2 ? 1 : 0;
  box(x - 7, y - 5, 14, 11, ink);
  box(x - 6, y - 6, 12, 13, ink);
  box(x - 6, y - 4, 12, 9, '#fff7e7');
  box(x - 5, y - 5, 10, 11, '#fff7e7');
  box(x - 3, y + 6, 4, 2, ink);
  box(x - 2, y + 5, 2, 2, '#fff7e7');
  sprite.forEach((row, i) =>
    [...row].forEach((key, j) => {
      if (key !== '.')
        box(
          x - Math.floor(row.length / 2) + j,
          y - Math.floor(sprite.length / 2) + i,
          1,
          1,
          icon === 'busy' ? '#188c91' : '#' + colors[key],
        );
    }),
  );
}

const skies = {
  dawn: { sky: ['#7783ce', '#e2a6cf', '#ffc799', '#ffe3a5'], cloud: '#fff3de99', far: '#ac819c', near: '#695982' },
  day: { sky: ['#408bd7', '#71c6f1', '#a0e3fa', '#ffefcc'], cloud: '#ffffffbf', far: '#75aed0', near: '#487ca6' },
  dusk: { sky: ['#524198', '#b168ae', '#ff9791', '#ffce88'], cloud: '#ffb6b388', far: '#805590', near: '#413978' },
  night: { sky: ['#10143b', '#242b64', '#443e86', '#83528e'], cloud: '#9585de44', far: '#443e78', near: '#222449' },
};

function skyline(c: Context, width: number, h: number, tick: number, time: ReturnType<typeof windowTime>) {
  const box = brush(c);
  const palette = skies[time.phase];
  const night = time.phase === 'night';
  const sky = c.createLinearGradient(0, 0, 0, h);
  palette.sky.forEach((color, i) => sky.addColorStop(i / (palette.sky.length - 1), color));
  c.fillStyle = sky;
  c.fillRect(0, 0, width, h);
  if (night) {
    for (let i = 0; i < width / 4.3; i++) {
      const x = (i * 53) % width,
        y = (i * i * 13 + 3) % Math.floor(h * 0.65);
      box(x, y, 1, 1, (tick + i) % 7 < 2 ? '#9387d1' : '#fff1ce');
      if (i % 11 === 0) {
        box(x - 1, y, 3, 1, '#ffdcc3');
        box(x, y - 1, 1, 3, '#fff9e4');
      }
    }
  }
  const center = Math.round(60 + time.progress * (width - 120));
  const top = Math.round(27 - Math.sin(time.progress * Math.PI) * 17);
  for (let y = -8; y <= 8; y++) {
    const d = Math.round(Math.sqrt(72 - y * y));
    box(center - d, top + y, d * 2, 1, night ? '#fff4ce' : '#ffed90');
    if (night && y >= -5 && y <= -3) box(center - 4, top + y, 3, 1, '#ebcfaa');
    if (night && y >= 1 && y <= 4) box(center + 1, top + y, 4, 1, '#ebcfaa');
  }
  for (let i = 0; i < width / 19; i++) {
    const x = (i * 31) % width,
      y = Math.floor(h * 0.38) + ((i * 77) % Math.floor(h * 0.32));
    box(x, y, 24, 2, palette.cloud);
    box(x + 5, y - 2, 10, 2, palette.cloud);
    box(x + 18, y + 3, 12, 1, palette.cloud);
  }
  for (let layer = 0; layer < 2; layer++)
    for (let i = 0; i * 11 < width + 5; i++) {
      const x = i * 11 - 5 * layer,
        y = h - 5 - Math.floor((((i * i * 7 + 19 * layer) % 23) * h) / 100) - 8 * (1 - layer);
      const shade = layer ? palette.near : palette.far;
      box(x, y, 10, h - y, shade);
      box(x + 2, y - 3, 5, 4, shade);
      if (i % 3 === 0) box(x + 2, y - 8, 1, 8, shade);
      for (let j = 1; j < h - y; j += 4)
        for (let k = 1; k < 9; k += 3)
          if ((k + i * j) % 7 < 3)
            box(x + k, y + j, 2, 2, time.phase === 'day' ? '#b6e2ed' : (i + j) % 3 ? '#ffcb89' : '#ee947f');
    }
}

function plant(c: Context, x: number, y: number) {
  const box = brush(c);
  box(x - 5, y - 7, 10, 7, ink);
  box(x - 6, y - 8, 12, 3, ink);
  box(x - 4, y - 6, 8, 5, '#d77557');
  box(x - 5, y - 7, 10, 2, '#ffca88');
  for (let i = 0; i < 7; i++) {
    const a = x + (i % 2 ? 1 : -1) * i,
      b = y - 19 + i;
    box(a, b, 2, 5, '#29635e');
    box(Math.min(x, a), b + 4, i + 1, 2, '#265053');
    box(a - 2, b - 1, 5, 4, i % 2 ? '#39ab84' : '#67cb82');
    box(a - 1, b - 2, 3, 2, '#b3e87e');
  }
}

function lights(c: Context, x: number, y: number) {
  const box = brush(c);
  const g = c.createRadialGradient(x, y, 1, x, y, 17);
  g.addColorStop(0, '#ffd75599');
  g.addColorStop(1, '#ff852300');
  c.fillStyle = g;
  c.fillRect(x - 17, y - 17, 34, 34);
  box(x - 1, y - 2, 3, 5, '#ffb954');
  box(x - 2, y - 1, 5, 3, '#ffca65');
  box(x - 1, y - 1, 3, 3, '#fff7be');
}

export function officeWindow(
  c: Context,
  tick: number,
  time: ReturnType<typeof windowTime>,
  accent: string,
  palette: Palette,
) {
  const box = brush(c);
  const { width } = c.canvas;
  const view = palette.window;
  skyline(c, width, 49, tick, time);
  box(0, 0, width, 49, view.tint);
  for (const x of [0, width - 41]) {
    box(x, 0, 41, 55, view.shelf);
    for (let row = 0; row < 2; row++) {
      box(x + 4, 5 + row * 20, 33, 17, view.recess);
      for (let i = 0; i < 7; i++) {
        const h = 7 + ((i * 7 + row + x) % 8);
        box(
          x + 6 + i * 4,
          21 + row * 20 - h,
          3,
          h,
          ['#c46d5d', '#fad18c', '#61b7a5', '#8984ce'][(i + row + x) % 4],
        );
        box(x + 6 + i * 4, 23 + row * 20 - h, 3, 1, '#ffe1a795');
      }
      box(x + 3, 21 + row * 20, 35, 2, view.ledge);
    }
  }
  const panes = Math.round((width - 84) / 35);
  for (let i = 0; i <= panes; i++) {
    const x = 41 + Math.round(i * (width - 84) / panes);
    box(x, 0, 3, 50, ink);
    box(x + 2, 0, 1, 50, view.frame);
  }
  box(41, 15, width - 82, 2, ink);
  box(0, 47, width, 7, view.sill);
  box(0, 47, width, 2, accent);
  for (const x of [52, width - 53]) {
    box(x, 0, 1, 13, ink);
    box(x - 4, 12, 9, 4, '#ffb846');
    box(x - 6, 15, 13, 3, '#db7050');
    lights(c, x, 19);
  }
  plant(c, 30, 51);
  plant(c, width - 28, 51);
}

function floor(c: Context, wood: Palette['floor']) {
  const box = brush(c);
  const { width, height } = c.canvas;
  box(0, 0, width, height, wood.gap);
  for (let i = 0; i * 9 < height; i++) {
    const y = i * 9;
    box(0, y, width, 8, i % 2 ? wood.plank : wood.alternate);
    box(0, y, width, 1, wood.bevel);
    for (let j = 0; j * 47 < width + 47; j++) {
      const x = j * 47 - ((i * 19) % 47);
      box(x, y, 1, 9, wood.seam);
      box(x + 4, y + 6, 8, 1, wood.knot);
      box(x + 8, y + 2, 22, 1, wood.grain);
    }
  }
  for (const x of [0, width - 5]) {
    box(x, 0, 5, height, wood.border);
    box(x + 1, 0, 2, height, wood.edge);
  }
}

export function hallway(c: Context, palette: Palette) {
  floor(c, palette.floor);
  const box = brush(c);
  for (const [i, style] of palette.rooms.entries()) {
    const x = Math.floor(c.canvas.width * (i ? .75 : .25));
    rounded(c, x - 19, 2, 39, 15, 3, ink);
    rounded(c, x - 18, 3, 37, 12, 2, style.rug);
    for (const side of [-1, 1]) {
      box(x + side * 15, 4, 1, 10, style.edge);
      for (let j = 0; j < 4; j++) box(x + side * j, 6 + j, 1, 3, style.trim);
    }
  }
}
export const sign = { x: 21, y: 13, width: 116, height: 23 };

export function partition(c: Context, accent: string, palette: Palette) {
  const panel = palette.partition;
  floor(c, palette.floor);
  const box = brush(c);
  const door = aisleX(c.canvas.width) - 16;
  box(door, 26, 32, 15, panel.threshold);
  box(door + 1, 26, 30, 13, '#335462');
  for (const y of [27, 37]) box(door + 2, y, 28, 1, accent);
  for (let x = door + 3; x < door + 30; x += 3) box(x, 29, 1, 7, '#487078');
  const w = door - 4;
  box(0, 32, w, 8, '#64324c77');
  box(0, 5, w, 32, ink);
  box(2, 8, w - 4, 26, panel.base);
  box(2, 9, w - 4, 14, panel.glass);
  box(2, 10, w - 4, 4, panel.sheen);
  for (let pane = 5; pane < w - 17; pane += 25) {
    for (let i = 0; i < 11; i++) {
      box(pane + 11 - i, 11 + i, 3, 1, panel.glint);
      box(pane + 16 - i, 11 + i, 1, 1, panel.glint);
    }
    box(pane - 3, 8, 2, 25, ink);
  }
  for (const y of [5, 23, 32]) {
    box(0, y, w, 4, ink);
    box(0, y + 1, w, 2, panel.rail);
    box(0, y + 1, w, 1, panel.rim);
  }
  for (const post of [0, w - 6]) {
    box(post, 4, 6, 34, ink);
    box(post + 1, 6, 4, 30, panel.post);
    box(post + 1, 6, 1, 30, panel.edge);
    box(post + 1, 5, 4, 2, accent);
  }
  plant(c, door - 17, 42);
  const { x, y, width, height } = sign;
  for (const hook of [x + 10, x + width - 13]) {
    box(hook, 4, 3, y - 3, ink);
    box(hook + 1, 5, 1, y - 5, '#ffcf75');
  }
  box(x + 2, y + 3, width, height, '#30223988');
  box(x, y, width, height, ink);
  box(x + 1, y + 1, width - 2, height - 2, accent);
  box(x + 3, y + 3, width - 6, height - 6, '#293148');
  for (const pin of [x + 5, x + width - 7]) box(pin, y + 10, 2, 2, accent);
}

export function deskRow(
  c: Context,
  { columns, deskX }: OfficeLayout,
  row: Member[],
  selected: string | undefined,
  reaction: Reaction | null,
  tick: number,
  accent: string,
  last: boolean,
  away: Set<string>,
  palette: Palette,
) {
  const { desk } = palette;
  floor(c, palette.floor);
  const box = brush(c);
  const height = c.canvas.height;
  for (let i = 0; i < columns; i++) {
    const x = deskX(i), y = 32;
    const a = away.has(row[i]?.id) ? undefined : row[i],
      busy = a?.mood === 'busy',
      chosen = a && a.id === selected;
    box(x - 29, y + 8, 58, 12, desk.shadow);
    box(x - 23, y + 13, 46, 7, chosen ? '#3c8b86' : desk.mat);
    box(x - 22, y + 14, 44, 5, chosen ? '#79edc6' : accent);
    box(x - 12, y - 19, 24, 27, ink);
    box(x - 10, y - 18, 20, 26, '#4b4268');
    box(x - 10, y - 18, 20, 3, accent);
    if (a) {
      c.save();
      c.translate(x - 11, y - 23 + ((tick + i) % (busy ? 2 : 6) < (busy ? 1 : 3) ? 0 : 1));
      animal(c, species(a.role), (tick + i * 3) % 19 === 2);
      c.restore();
      bubble(c, x + 14, y - 25, chosen && reaction ? reaction : a.mood, tick);
    }
    for (const dx of [-23, 18]) box(x + dx, y + 6, 5, 11, ink);
    box(x - 26, y - 3, 52, 13, ink);
    box(x - 25, y - 2, 50, 7, desk.top);
    box(x - 25, y + 4, 50, 1, desk.rim);
    box(x - 25, y + 6, 50, 3, desk.front);
    if (!a) continue;
    box(x - 16, y, 16, 4, ink);
    box(x - 15, y + 1, 14, 2, '#8290a8');
    box(x - 24, y - 12, 17, 12, ink);
    box(x - 23, y - 11, 15, 9, '#5d5f80');
    box(x - 17, y - 7, 3, 2, busy ? '#82ffcd' : '#b9c5ea');
    box(x - 17, y - 1, 3, 2, ink);
    if (busy) for (const dx of [-6, 1]) box(x + dx, y - 2 + ((tick + dx) % 2), 4, 2, '#fff2cd');
    box(x + 14, y - 5, 6, 7, ink);
    box(x + 15, y - 4, 4, 5, '#fff3d5');
    box(x + 20, y - 4, 2, 3, '#ffe2ae');
    if (tick % 3) box(x + 16, y - 8 - (tick % 3), 1, 2, '#fff5d6');
  }
  if (last) {
    plant(c, 7, height - 7);
    plant(c, c.canvas.width - 7, height - 7);
  }
}

function speech(c: Context, x: number, y: number, tick: number) {
  const box = brush(c);
  box(x - 7, y - 5, 14, 11, ink);
  box(x - 6, y - 6, 12, 13, ink);
  box(x - 4, y + 6, 4, 3, ink);
  box(x - 6, y - 4, 12, 9, '#b1ffe2');
  box(x - 5, y - 5, 10, 11, '#b1ffe2');
  box(x - 3, y + 5, 2, 3, '#b1ffe2');
  for (let i = 0; i < 3; i++) {
    const h = 1 + (tick + i * 2) % 3;
    box(x - 4 + i * 3, y - h, 2, 2 * h + 1, '#126356');
  }
}

export function walker(c: Context, kind: Species, dx: number, dy: number, step: number,
  selected: boolean, speaking: boolean, reaction: Reaction | null) {
  const box = brush(c);
  const fur = coats[kind];
  c.clearRect(0, 0, 40, 44);
  rounded(c, 9, 37, 22, 5, 2, selected ? '#67efc9' : '#48283988');
  c.save();
  c.translate(20, 0);
  if (dx > 0) c.scale(-1, 1);
  const stride = [0, 1, 0, -1][step];
  for (const side of [-1, 1]) {
    const x = side * 4 - 3 - (dx ? side * stride * 2 : 0);
    const y = 35 - Math.max(0, side * stride * 2);
    box(x, y, 6, 5, ink);
    box(x + 1, y + 1, 4, 3, '#' + fur.l);
  }
  c.translate(-11, 15 - Math.abs(stride));
  animal(c, kind);
  if (dy < 0) {
    // Keep the ears and silhouette, replacing the face and chest with the back of the coat.
    for (let y = 5; y < 20; y++) {
      const row = art.cat[y];
      const left = row.indexOf('#') + 1;
      const right = y >= 14 ? row.indexOf('#', 12) : row.lastIndexOf('#');
      box(left, y, right - left, 1, '#' + (y === 14 ? colors.g : y === 13 || y === 19 ? fur.d : fur.a));
    }
    box(8, 5, 1, 3, '#' + fur.d);
    box(11, 5, 2, 4, '#' + fur.d);
    rounded(c, 8 + stride, 16, 6, 5, 2, ink);
    box(9 + stride, 17, 4, 3, '#' + fur.l);
  }
  c.restore();
  if (reaction) bubble(c, 29, 8, reaction, step);
  else if (speaking) speech(c, 29, 8, step);
}

function rounded(c: Context, x: number, y: number, w: number, h: number, radius: number, color: string) {
  const box = brush(c);
  box(x, y + radius, w, h - 2 * radius, color);
  for (let i = 0; i < radius; i++) {
    const dx = Math.round(radius - Math.sqrt(radius ** 2 - (radius - i - .5) ** 2));
    box(x + dx, y + i, w - 2 * dx, 1, color);
    box(x + dx, y + h - i - 1, w - 2 * dx, 1, color);
  }
}

function meetingWall(c: Context, index: number, occupied: boolean, palette: Palette) {
  const { meeting } = palette;
  const box = brush(c);
  const { wall, board, trim } = palette.rooms[index];
  const w = c.canvas.width;
  box(4, 0, w - 8, 32, wall);
  for (let x = 7; x < w - 4; x += 8) {
    box(x, 0, 1, 31, '#512c4755');
    box(x + 1, 0, 1, 31, meeting.wallLight);
  }
  box(4, 0, w - 8, 4, '#43263d66');
  box(4, 30, w - 8, 5, meeting.rail);
  box(4, 30, w - 8, 1, meeting.rim);
  box(4, 35, w - 8, 2, '#5b2b4544');
  box(12, 4, w - 24, 27, ink);
  box(13, 5, w - 26, 25, trim);
  box(14, 6, w - 28, 23, meeting.frame);
  box(15, 7, w - 30, 21, '#162938');
  box(16, 8, w - 32, 19, board);
  box(11, 28, w - 22, 3, '#663649');
  box(11, 28, w - 22, 1, meeting.chalkTray);
  box(w - 40, 26, 6, 1, '#fff3d9');
  box(w - 31, 24, 10, 3, '#f7ac67');
  box(w - 31, 26, 10, 1, '#a75841');
  if (occupied) box(19, 24, 3, 3, '#89ffbf');
  for (const x of [8, w - 9]) {
    box(x, 0, 1, 11, ink);
    box(x - 2, 10, 5, 5, ink);
    box(x - 4, 13, 9, 4, ink);
    box(x - 1, 11, 3, 3, trim);
    box(x - 3, 14, 7, 2, '#ee8052');
    lights(c, x, 18);
  }
}

function conferenceTable(c: Context, index: number, live: boolean, palette: Palette) {
  const { meeting } = palette;
  const room = palette.rooms[index];
  const box = brush(c);
  rounded(c, 35, 50, 42, 165, 15, '#241f394d');
  rounded(c, 34, 44, 43, 168, 16, ink);
  rounded(c, 35, 46, 41, 164, 15, meeting.tableSide);
  rounded(c, 35, 45, 41, 161, 15, room.rim);
  rounded(c, 37, 47, 37, 157, 13, room.table);
  for (let x = 42; x <= 70; x += 7) {
    box(x, 55, 1, 141, room.seam);
    for (let y = 56 + x % 13; y < 187; y += 29) box(x - 3, y, 1, 12, meeting.grain);
  }
  for (const [i, row] of seatRows.entries()) {
    const x = i % 2 ? 59 : 40, y = row + 6;
    if (index && (i === 1 || i === 2)) {
      rounded(c, x - 2, y, 16, 11, 2, ink);
      box(x - 1, y + 1, 14, 7, '#4e5479');
      box(x + 1, y + 2, 5, 1, '#82ebd1');
      box(x + 2, y + 4, 8, 1, '#b5a6ff');
      box(x + 2, y + 6, 4, 1, '#ffa990');
      box(x - 3, y + 9, 18, 2, '#abaac3');
      box(x - 3, y + 11, 18, 1, ink);
    } else {
      box(x + 1, y + 1, 11, 12, meeting.objectShadow);
      box(x, y, 11, 12, meeting.paper);
      box(x, y, 11, 2, '#8693b8');
      for (const dy of [4, 6, 8]) box(x + 2, y + dy, dy === 8 ? 4 : 7, 1, '#aea3aa');
      box(x + 12, y + 2, 1, 9, '#523b53');
      box(x + 12, y + 10, 1, 1, '#ffc467');
    }
    const cup = i % 2 ? 45 : 64;
    box(cup - 5, y + 9, 12, 2, meeting.cupShadow);
    box(cup + 3, y + 4, 4, 5, ink);
    box(cup - 4, y + 2, 9, 8, ink);
    box(cup - 3, y + 2, 7, 7, meeting.cup);
    box(cup - 2, y + 3, 5, 2, '#76403d');
    box(cup + 4, y + 5, 2, 3, '#ffe9b2');
  }
  rounded(c, 46, 122, 19, 11, 4, ink);
  rounded(c, 47, 122, 17, 9, 3, '#555475');
  for (let x = 49; x < 63; x += 3) box(x, 124, 1, 3, '#302642');
  box(53, 129, 5, 1, live ? '#70ffc1' : '#f5b490');
}

export function conferenceRoom(
  c: Context, index: number, people: Attendee[], selected: string | undefined,
  reaction: Reaction | null, tick: number, walking: ReadonlyMap<string, unknown>,
  palette: Palette,
) {
  const { meeting } = palette;
  floor(c, palette.floor);
  const box = brush(c);
  const { rug, edge, seat, trim } = palette.rooms[index];
  meetingWall(c, index, people.length > 0, palette);
  const { width, height: bottom } = c.canvas;
  const inset = (width - roomWidth) / 2;
  const wall = 36 + inset;
  for (const x of [0, width - wall]) {
    box(x, bottom - 7, wall, 7, ink);
    box(x + 1, bottom - 6, wall - 2, 4, meeting.divider);
    box(x + 1, bottom - 6, wall - 2, 1, trim);
  }
  if (inset >= 18) {
    for (const x of [14, width - 14]) {
      plant(c, x, 61);
      plant(c, x, 219);
    }
  }
  c.save();
  c.translate(inset, 0);
  rounded(c, 7, 40, 97, 182, 10, meeting.shadow);
  rounded(c, 7, 39, 97, 181, 10, rug);
  rounded(c, 9, 41, 93, 177, 8, edge);
  rounded(c, 10, 42, 91, 175, 7, rug);
  for (const y of seatRows) {
    for (const x of seatColumns) {
      rounded(c, x - 13, y + 6, 26, 20, 5, '#241c3f66');
      rounded(c, x - 12, y, 25, 24, 5, ink);
      rounded(c, x - 11, y + 1, 23, 21, 4, seat);
      rounded(c, x - 9, y + 3, 19, 16, 3, rug);
      box(x < roomWidth / 2 ? x - 11 : x + 11, y + 5, 1, 13, trim);
      for (const dx of [-5, 0, 5]) box(x + dx, y + 10, 1, 2, seat);
      box(x - 9, y + 20, 19, 1, edge);
    }
  }
  conferenceTable(c, index, people.some(a => a.speaking), palette);
  if (bottom > baseHeight && !walking.size && !people.some(a => a.standing)) {
    plant(c, 18, bottom - 7);
    plant(c, 92, bottom - 7);
  }
  people.forEach(({ x, y, member, standing, speaking }, i) => {
    if (walking.has(member.id)) return;
    if (standing) rounded(c, x - 10, y + 19, 20, 5, 2, '#66314b88');
    c.save();
    c.translate(x - 11, y + ((tick + i) % 4 < 2 ? 0 : 1));
    animal(c, species(member.role), (tick + i * 3) % 19 === 2);
    c.restore();
    const iconX = standing ? x + 11 : x + (x > roomWidth / 2 ? -15 : 15);
    if (member.id === selected && reaction) bubble(c, iconX, y - 5, reaction, tick);
    else if (speaking) speech(c, iconX, y - 5, tick);
    else if (member.mood === 'waiting') bubble(c, iconX, y - 5, 'waiting', tick);
  });
  c.restore();
}
