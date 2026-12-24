import test from 'node:test';
import assert from 'node:assert/strict';
import { filterParts, sourcesFor } from '../src/componentReport.ts';

const rows = [
  ['U1', 'STM32', 'PART-A', 'QFP', 'MCU', 'indexed', '', '', ''],
  ['Y1', '8 MHz', '', 'OSC', 'ASE', 'missing', '', 'PART-B', 'missing_mpn, series_conflict'],
];
test('part filters separate missing MPN, STEP, and conflicting evidence', () => {
  for (const mode of ['step', 'missing', 'conflict'])
    assert.deepEqual(filterParts(rows, '', mode), [rows[1]]);
  assert.deepEqual(filterParts(rows, ' qfp ', 'all'), [rows[0]]);
  assert.deepEqual(filterParts(rows, 'part-a', 'missing'), []);
});
test('an exact MPN takes precedence over candidate links', () => {
  const docs = [{ mpn: 'PART-A' }, { mpn: 'PART-B' }, { mpn: 'PART-B1' }];
  assert.deepEqual(sourcesFor(rows[1], docs), [docs[1]]);
  const row = rows[1].slice();
  row[2] = 'part-a';
  assert.deepEqual(sourcesFor(row, docs), [docs[0]]);
});

import { bomChanges, customExample } from '../src/partEdits.ts';
test('BOM batches leave blanks untouched and preserve an explicit return to assembly', () => {
  assert.deepEqual(bomChanges(['R1', 'R2'], { mpn: ' P1 ', value: '', lcsc: 'c123', dnp: 'no' }), {
    refs: ['R1', 'R2'],
    mpn: 'P1',
    lcsc: 'C123',
    dnp: false,
  });
  assert.deepEqual(bomChanges(['R3'], { dnp: 'yes' }), { refs: ['R3'], dnp: true });
});
test('local STEP digest checks are distinct from conflicts and absent files', () => {
  const local = rows[0].slice();
  local[5] = 'digest_matched';
  const changed = local.slice();
  changed[5] = changed[8] = 'model_conflict';
  for (const mode of ['step', 'conflict'])
    assert.deepEqual(filterParts([local, changed], '', mode), [changed]);
});
test('single-contact example binds the chosen project library', () => {
  const pair = customExample('Review');
  assert.match(pair.symbol, /"Footprint" "Review:Contact"/);
  assert.match(pair.footprint, /\(pad "1" smd/);
});
