import art from './cat.json';

export type Mood = 'busy' | 'waiting' | 'idle';
export type Reaction = 'heart' | 'fish' | 'sleep';
export type Member = { id: string; name: string; role: string; mood: Mood };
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

export function animal(c: Context, kind: Species, blink = false, coat = 0) {
  const box = brush(c);
  const fur = kind === 'cat' ? art.coats[coat] : coats[kind];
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

function skyline(c: Context, width: number, h: number, tick: number) {
  const box = brush(c);
  const sky = c.createLinearGradient(0, 0, 0, h);
  ['#262558', '#5345a0', '#b168ae', '#ff9791', '#ffce88'].forEach((s, i) => sky.addColorStop(i / 4, s));
  c.fillStyle = sky;
  c.fillRect(0, 0, width, h);
  for (let i = 0; i < 52; i++) {
    const x = (i * 53) % width,
      y = (i * i * 13 + 3) % Math.floor(h * 0.65);
    box(x, y, 1, 1, (tick + i) % 7 < 2 ? '#9387d1' : '#fff1ce');
    if (i % 11 === 0) {
      box(x - 1, y, 3, 1, '#ffdcc3');
      box(x, y - 1, 1, 3, '#fff9e4');
    }
  }
  const moon = Math.floor(width * 0.73),
    top = Math.floor(h * 0.23);
  for (let y = -8; y <= 8; y++) {
    const d = Math.round(Math.sqrt(72 - y * y));
    box(moon - d, top + y, d * 2, 1, '#ffedb5');
  }
  for (let i = 0; i < 12; i++) {
    const x = (i * 31) % width,
      y = Math.floor(h * 0.38) + ((i * 77) % Math.floor(h * 0.32));
    box(x, y, 24, 2, '#ffa8ad88');
    box(x + 5, y - 2, 10, 2, '#ffb6b388');
    box(x + 18, y + 3, 12, 1, '#fdbcc499');
  }
  for (let layer = 0; layer < 2; layer++)
    for (let i = 0; i < 22; i++) {
      const x = i * 11 - 5 * layer,
        y = h - 5 - Math.floor((((i * i * 7 + 19 * layer) % 23) * h) / 100) - 8 * (1 - layer);
      const shade = layer ? '#413978' : '#805590';
      box(x, y, 10, h - y, shade);
      box(x + 2, y - 3, 5, 4, shade);
      if (i % 3 === 0) box(x + 2, y - 8, 1, 8, shade);
      for (let j = 1; j < h - y; j += 4)
        for (let k = 1; k < 9; k += 3)
          if ((k + i * j) % 7 < 3) box(x + k, y + j, 2, 2, (i + j) % 3 ? '#ffcb89' : '#ee947f');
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

export function balcony(c: Context, tick: number) {
  const box = brush(c);
  skyline(c, 222, 109, tick);
  for (let x = 0; x < 222; x++) box(x, Math.round(4 + 9 * Math.abs(Math.sin(x / 24))), 1, 1, ink);
  for (let x = 6; x < 222; x += 16) lights(c, x, Math.round(7 + 9 * Math.abs(Math.sin(x / 24))));
  box(0, 100, 222, 3, ink);
  for (let x = 2; x < 222; x += 14) box(x, 103, 2, 7, ink);
  box(0, 109, 222, 41, '#a55355');
  box(0, 109, 222, 3, '#ffbd7f');
  for (let i = 0; i < 5; i++) {
    box(0, 113 + i * 7, 222, 5, '#dc805e');
    box(0, 113 + i * 7, 222, 1, '#f8a572');
    for (let x = (i * 23) % 53; x < 222; x += 53) box(x, 113 + i * 7, 1, 6, '#a45452');
  }
  box(58, 122, 106, 18, '#7e4054');
  box(61, 120, 100, 18, '#f6a487');
  box(63, 121, 96, 16, '#ffdb98');
  box(66, 122, 90, 14, '#e77462');
  box(69, 124, 84, 10, '#c55957');
  for (const x of [1, 188]) {
    c.save();
    c.translate(x + 15, 125);
    c.scale(2, 2);
    plant(c, 0, 0);
    c.restore();
  }
  plant(c, 32, 130);
  plant(c, 186, 133);
  for (const x of [30, 41, 174, 188]) lights(c, x, x % 2 ? 94 : 88);
}

export function pet(c: Context, tick: number, coat: number, icon: Mood | Reaction, x: number, y: number) {
  balcony(c, tick);
  c.save();
  c.translate(x - 33, y - 65 + (tick % 6 < 3 ? 0 : 2));
  c.scale(3, 3);
  animal(c, 'cat', icon === 'sleep' || tick % 19 === 2, coat);
  c.restore();
  c.save();
  c.translate(x > 169 ? x - 36 : x + 36, Math.max(15, y - 68));
  c.scale(2, 2);
  bubble(c, 0, 0, icon, tick);
  c.restore();
}

export function seat(index: number) {
  return { x: 43 + (index % 3) * 68, y: 83 + Math.floor(index / 3) * 52 };
}

export function office(
  c: Context,
  team: Member[],
  selected: number,
  reaction: Reaction | null,
  tick: number,
) {
  const box = brush(c);
  skyline(c, 222, 49, tick);
  for (const x of [0, 181]) {
    box(x, 0, 41, 55, '#60394a');
    for (let row = 0; row < 2; row++) {
      box(x + 4, 5 + row * 20, 33, 17, '#382744');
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
      box(x + 3, 21 + row * 20, 35, 2, '#dd8961');
    }
  }
  for (const x of [41, 75, 110, 145, 179]) {
    box(x, 0, 3, 50, ink);
    box(x + 2, 0, 1, 50, '#9b5b5c');
  }
  box(41, 15, 140, 2, ink);
  box(0, 47, 222, 7, '#6c374a');
  box(0, 47, 222, 2, '#ffbe77');
  for (const x of [52, 169]) {
    box(x, 0, 1, 13, ink);
    box(x - 4, 12, 9, 4, '#ffb846');
    box(x - 6, 15, 13, 3, '#db7050');
    lights(c, x, 19);
  }
  box(0, 54, 222, 117, '#944650');
  for (let i = 0; i < 14; i++) {
    const y = 54 + i * 9;
    box(0, y, 222, 8, i % 2 ? '#c57056' : '#d3805d');
    box(0, y, 222, 1, '#e79865');
    for (let j = 0; j < 6; j++) {
      const x = j * 47 - ((i * 19) % 47);
      box(x, y, 1, 9, '#a65854');
      box(x + 4, y + 6, 8, 1, '#b26251');
      box(x + 8, y + 2, 22, 1, '#de895d');
    }
  }
  plant(c, 30, 51);
  plant(c, 194, 51);
  for (let i = 0; i < 6; i++) {
    const { x, y } = seat(i);
    const a = team[i],
      busy = a?.mood === 'busy',
      chosen = i === selected;
    box(x - 29, y + 8, 58, 12, '#62324b77');
    box(x - 23, y + 13, 46, 7, chosen ? '#3c8b86' : '#a5484c');
    box(x - 22, y + 14, 44, 5, chosen ? '#79edc6' : '#f19863');
    box(x - 12, y - 19, 24, 27, ink);
    box(x - 10, y - 18, 20, 26, '#4b4268');
    if (a) {
      c.save();
      c.translate(x - 11, y - 23 + ((tick + i) % (busy ? 2 : 6) < (busy ? 1 : 3) ? 0 : 1));
      animal(c, species(a.role), (tick + i * 3) % 19 === 2);
      c.restore();
      bubble(c, x + 14, y - 25, chosen && reaction ? reaction : a.mood, tick);
    }
    for (const dx of [-23, 18]) box(x + dx, y + 6, 5, 11, ink);
    box(x - 26, y - 3, 52, 13, ink);
    box(x - 25, y - 2, 50, 7, '#ffa971');
    box(x - 25, y + 4, 50, 1, '#ffda8d');
    box(x - 25, y + 6, 50, 3, '#b55942');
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
    if (chosen) {
      box(x - 4, y + 23, 9, 2, '#79edc6');
      box(x - 2, y + 21, 5, 2, '#79edc6');
      box(x, y + 20, 1, 1, '#79edc6');
    }
  }
  plant(c, 7, 159);
  plant(c, 215, 159);
}
