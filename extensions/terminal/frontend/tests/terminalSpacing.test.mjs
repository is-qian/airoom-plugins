import assert from 'node:assert/strict';
import test from 'node:test';
import { letterSpacing, readSpacing, saveSpacing } from '../src/terminalSpacing.ts';

test('corrects wide fallback metrics and preserves compact monospace cells', () => {
  assert.equal(letterSpacing('compact', 11.4, 0, 1), -5);
  assert.equal(letterSpacing('compact', 7.28, 0, 1), -1);
  assert.equal(letterSpacing('compact', 6.28, -1, 1), -1);
  assert.equal(letterSpacing('compact', 0, -1, 1), -1);
});

test('spacing changes use device pixels without accumulating adjustment', () => {
  for (const dpr of [1, 1.25, 1.5, 2]) {
    let current = 0;
    for (const mode of ['compact', 'normal', 'wide', 'compact']) {
      const next = letterSpacing(mode, 7.28 + current / dpr, current, dpr);
      const fitted = Math.round((7.28 + next / dpr) * 72) / 72;
      assert.equal(letterSpacing(mode, fitted, next, dpr), next);
      assert.ok(Math.abs(fitted - { compact: 6.25, normal: 7.25, wide: 8.25 }[mode]) <= 0.51 / dpr);
      current = next;
    }
  }
});

test('uses compact spacing when storage is unavailable or invalid', () => {
  assert.equal(readSpacing(), 'compact');
  assert.doesNotThrow(() => saveSpacing('normal'));
  const storage = new Map();
  Object.defineProperty(globalThis, 'localStorage', {
    configurable: true, value: { getItem: key => storage.get(key), setItem: (key, value) => storage.set(key, value) },
  });
  try {
    for (const mode of ['wide', 'normal', 'compact']) {
      saveSpacing(mode);
      assert.equal(readSpacing(), mode);
    }
    storage.set('airoom:terminal:spacing', 'invalid');
    assert.equal(readSpacing(), 'compact');
  } finally {
    delete globalThis.localStorage;
  }
});
