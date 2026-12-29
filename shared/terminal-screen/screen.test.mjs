import assert from 'node:assert/strict';
import test from 'node:test';
import { parseTerminalScreen } from './index.ts';

test('shared terminal parser retains styles and bounds cursor padding', () => {
  const lines = parseTerminalScreen('\x1b[1;31mred\x1b[0m\n\x1b[999999999Gx');
  assert.deepEqual(lines[0], [{ text: 'red', fg: '#f87171', bold: true }]);
  assert.equal(lines[1].map(span => span.text).join(''), ' '.repeat(4096) + 'x');
});
