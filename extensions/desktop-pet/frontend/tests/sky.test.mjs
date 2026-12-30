import test from 'node:test';
import assert from 'node:assert/strict';
import { preferences } from '../src/preferences.ts';
import { skyAt, watchSky } from '../src/sky.ts';

test('automatic sky follows local time across all four boundaries and midnight', () => {
  for (const [hour, minute, expected] of [
    [0, 0, 'night'], [4, 59, 'night'], [5, 0, 'dawn'], [7, 59, 'dawn'],
    [8, 0, 'day'], [16, 59, 'day'], [17, 0, 'dusk'], [18, 59, 'dusk'],
    [19, 0, 'night'], [23, 59, 'night'],
  ]) {
    const date = new Date(2026, 11, 30, hour, minute);
    assert.equal(skyAt('auto', date), expected);
    for (const mode of ['day', 'night']) assert.equal(skyAt(mode, date), mode);
  }
});

test('old day/night choices start in auto without losing pet preferences', () => {
  for (const dark of [true, false]) {
    const cfg = preferences({ dark, coat: 2, chase: true });
    assert.equal(cfg.sky, 'auto');
    assert.equal(cfg.coat, 2);
    assert.equal(cfg.chase, true);
  }
  assert.equal(preferences({ sky: 'invalid' }).sky, 'auto');
  for (const sky of ['auto', 'day', 'night']) assert.equal(preferences({ sky }).sky, sky);
});

test('one timer refreshes on minute, focus and resume and stops on unmount', () => {
  const timers = new Map();
  let ticks = 0;
  globalThis.window = Object.assign(new EventTarget(), {
    setTimeout(fn, ms) {
      assert.ok(ms > 0 && ms <= 60000);
      timers.set(ticks, fn);
      return ticks;
    },
    clearTimeout(id) { timers.delete(id); },
  });
  globalThis.document = Object.assign(new EventTarget(), { hidden: false });
  try {
    const stop = watchSky(() => ticks++);
    assert.equal(ticks, 1);
    timers.get(1)();
    window.dispatchEvent(new Event('focus'));
    assert.equal(ticks, 3);
    assert.equal(timers.size, 1);
    document.hidden = true;
    document.dispatchEvent(new Event('visibilitychange'));
    assert.equal(timers.size, 0);
    document.hidden = false;
    document.dispatchEvent(new Event('visibilitychange'));
    assert.equal(ticks, 4);
    stop();
    window.dispatchEvent(new Event('focus'));
    document.dispatchEvent(new Event('visibilitychange'));
    assert.equal(ticks, 4);
    assert.equal(timers.size, 0);
  } finally {
    delete globalThis.window;
    delete globalThis.document;
  }
});
