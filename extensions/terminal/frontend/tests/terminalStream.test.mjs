import assert from 'node:assert/strict';
import test from 'node:test';
import { inputQueue, outputDelta } from '../src/terminalStream.ts';

test('streams split ANSI sequences once and detects clear or replacement', () => {
  const first = '项目 ❯ echo \x1b[';
  assert.equal(outputDelta('', first), first);
  assert.equal(outputDelta(first, first), '');
  assert.equal(outputDelta(first, first + '31m红'), '31m红');
  assert.equal(outputDelta(first, ''), null);
  assert.equal(outputDelta(first, 'new shell'), null);
});

test('preserves the parser when the host trims the start of a full snapshot', () => {
  const previous = 'x'.repeat(65530) + '\r\n❯ \x1b[';
  const next = '2K命令';
  assert.equal(outputDelta(previous, (previous + next).slice(-65536)), next);
  assert.equal(outputDelta(previous, 'y'.repeat(65536)), null);
});

test('handles long runs of identical characters when the output window rolls', () => {
  const previous = 'x'.repeat(65536);
  const next = 'a'.repeat(24000);
  assert.equal(outputDelta(previous, previous.slice(next.length) + next), next);
});

test('serializes typing, arrows and enter while the host is busy', async () => {
  let done;
  const writes = [];
  const queue = inputQueue(data => {
    writes.push(data);
    if (writes.length === 1) return new Promise(resolve => { done = resolve; });
  }, assert.fail);
  const drain = queue.send('echo ');
  queue.send('ab');
  queue.send('\x1b[D');
  queue.send('中\r');
  assert.deepEqual(writes, ['echo ']);
  done();
  await drain;
  assert.deepEqual(writes, ['echo ', 'ab\x1b[D中\r']);
});

test('never submits buffered input after a failed write or a session switch', async () => {
  for (const closed of [false, true]) {
    const writes = [];
    const errors = [];
    const queue = inputQueue(async data => {
      writes.push(data);
      if (writes.length === 1) throw new Error('closed');
    }, error => errors.push(error.message));
    const drain = queue.send('a');
    queue.send('\r');
    if (closed) queue.dispose();
    await drain;
    await queue.send('b');
    assert.deepEqual(writes, closed ? ['a'] : ['a', 'b']);
    assert.deepEqual(errors, closed ? [] : ['closed']);
  }
});
