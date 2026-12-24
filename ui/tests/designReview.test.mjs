import test from 'node:test';
import assert from 'node:assert/strict';
import { uniqueHit, marker, regionMatches, describeAnchor, reviewPrompt } from '../src/designReview.ts';
import { boardModel } from '../src/boardModel.ts';
import { exampleBoard } from '../src/hardwareExample.ts';

test('probe rejects duplicate symbols and repeated sheets but still resolves a unique footprint', () => {
  const pcb = ['U2', 'pcb', '0', 'board', '20', '12'];
  const sheet = ['U2', 'schematic', '1', 'root', '70', '24'];
  const probe = { rows: [pcb, sheet], sharedSheet: true };
  assert.equal(uniqueHit(probe, false), undefined);
  assert.equal(uniqueHit(probe, true), pcb);
  assert.equal(uniqueHit({ ...probe, sharedSheet: false, rows: [sheet, sheet] }, false), undefined);
  assert.equal(uniqueHit({ ...probe, incomplete: true }, true), undefined);
});

test('SVG marker follows a cropped board and rejects unknown coordinates', () => {
  const hit = ['U1', 'pcb', '0', 'board', '25', '10'];
  assert.deepEqual(marker('<svg viewBox="5 -5 40 60">', hit), { x: 50, y: 25, ref: 'U1' });
  for (const bounds of ['0 0 10 20', '0 0 0 0', '0 0 -10 2', '0 0 a b']) {
    assert.equal(marker('<svg viewBox="' + bounds + '">', hit), undefined);
  }
});

test('issues cannot drift across changes in revision, side, index, sheet or drawing', () => {
  const issue = {
    revision: 'a',
    anchor: { view: 'schematic', index: 2, page: 's', drawing: 'g', box: [1, 2, 3, 4] },
  };
  const key = ['a', 'schematic', 2, 's', 'g'];
  assert.equal(regionMatches(issue, ...key), true);
  for (let i = 0; i < key.length; i++) {
    assert.equal(regionMatches(issue, ...key.map((v, j) => (i === j ? 'other' : v))), false);
  }
  assert.match(describeAnchor(issue.anchor), /X\/Y\/W\/H 1.00%/);
  assert.equal(describeAnchor({ ref: 'R1' }), 'R1');
});

test('the review prompt cites page leads without promoting an unselected candidate', () => {
  const a = { ref: 'Y1', candidate: 'unselected', pdfStatus: 'unregistered', excerpts: [] };
  assert.doesNotMatch(reviewPrompt(a, false), /unselected/);
  const result = reviewPrompt(
    {
      ...a,
      mpn: 'ABC',
      pdf: { sha256: 'hash' },
      excerpts: [{ topic: 'operating', page: 24, line: 'do not copy' }],
    },
    true,
  );
  assert.match(result, /operating p.24/);
  assert.doesNotMatch(result, /do not copy/);
  assert.match(result, /hash/);
});

test('3D highlights only a body with the exact reference', () => {
  const withPads=exampleBoard.replaceAll('(pad "1" (net','(pad "1" smd rect (at 0 0) (size 1 2) (layers "F.Cu") (net');
  assert.equal(boardModel(exampleBoard, 'R1').highlighted,false);
  assert.equal(boardModel(withPads, 'R1').blocks.filter((b) => b.kind === 'selected').length, 1);
  assert.equal(boardModel(withPads, 'R').highlighted, false);
});
