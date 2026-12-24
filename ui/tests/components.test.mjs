import test from 'node:test';
import assert from 'node:assert/strict';
import { customExample } from '../src/partEdits.ts';
test('single-contact example binds the chosen project library', () => {
  const pair = customExample('Review');
  assert.match(pair.symbol, /"Footprint" "Review:Contact"/);
  assert.match(pair.footprint, /\(pad "1" smd/);
});
