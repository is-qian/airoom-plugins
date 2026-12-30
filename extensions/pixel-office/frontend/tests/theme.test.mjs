import assert from 'node:assert/strict';
import test from 'node:test';
import { palettes, readTheme, saveTheme } from '../src/theme.ts';

test('the office defaults to dark and remembers either choice', t => {
  const values = new Map();
  const original = Object.getOwnPropertyDescriptor(globalThis, 'localStorage');
  t.after(() => {
    if (original) Object.defineProperty(globalThis, 'localStorage', original);
    else delete globalThis.localStorage;
  });
  Object.defineProperty(globalThis, 'localStorage', {
    configurable: true,
    value: {
      getItem: key => values.get(key) ?? null,
      setItem: (key, value) => values.set(key, value),
    },
  });
  assert.equal(readTheme(), 'dark');
  for (const theme of ['light', 'dark']) {
    saveTheme(theme);
    assert.equal(readTheme(), theme);
  }
  values.forEach((_, key) => values.set(key, 'unknown'));
  assert.equal(readTheme(), 'dark');
  Object.defineProperty(globalThis, 'localStorage', {
    configurable: true,
    get() { throw new Error('Storage unavailable'); },
  });
  assert.equal(readTheme(), 'dark');
  assert.doesNotThrow(() => saveTheme('light'));
});

test('the dark palette reduces brightness across the main office surfaces', () => {
  const brightness = hex => {
    const [r, g, b] = hex.slice(1).match(/../g).map(channel => parseInt(channel, 16));
    return .21 * r + .72 * g + .07 * b;
  };
  const surfaces = p => [
    p.floor.plank, p.floor.alternate, p.desk.top, p.partition.glass,
    ...p.rooms.flatMap(room => [room.wall, room.rug, room.table]),
  ].map(brightness);
  const light = surfaces(palettes.light);
  surfaces(palettes.dark).forEach((value, i) => assert.ok(value < light[i]));
});
