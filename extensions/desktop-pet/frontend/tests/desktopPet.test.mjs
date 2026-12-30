import test from 'node:test';
import assert from 'node:assert/strict';
import { preferences, readPreferences, preferenceKey } from '../src/preferences.ts';

test('keeps valid preferences and bounds the desktop window', () => {
  for (const size of [90, 180, 280]) {
    const pet = {
      style: 2,
      coat: 1,
      size,
      chase: true,
      follow: false,
      quiet: true,
      alerts: false,
      sky: 'night',
    };
    assert.deepEqual(preferences(pet), pet);
  }
  for (const size of [89, 281, 150.5, '180', null]) {
    assert.deepEqual(
      preferences({ size, style: -1, coat: 3, follow: 'false', alerts: 0 }),
      preferences(null),
    );
  }
});

test('migrates the old coat and respects reduced motion when storage is unavailable', () => {
  globalThis.window = { matchMedia: () => ({ matches: true }) };
  const values = new Map([['roomies.pet.coat', '2']]);
  globalThis.localStorage = { getItem: (k) => values.get(k) };
  try {
    assert.equal(readPreferences().coat, 2);
    assert.equal(readPreferences().chase, false);
    assert.equal(readPreferences().quiet, true);
    values.set(preferenceKey, '{"style":1,"quiet":false}');
    assert.equal(readPreferences().style, 1);
    assert.equal(readPreferences().quiet, false);
    values.set(preferenceKey, '{');
    assert.deepEqual(readPreferences(), preferences({}, true));
    delete globalThis.localStorage;
    assert.deepEqual(readPreferences(), preferences({}, true));
  } finally {
    delete globalThis.localStorage;
    delete globalThis.window;
  }
});
