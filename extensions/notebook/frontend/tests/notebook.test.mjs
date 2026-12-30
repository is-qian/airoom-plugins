import assert from 'node:assert/strict';
import test from 'node:test';
import { draftFromMessages } from '../src/notebook.ts';

const first = { id: 'first', sender_name: 'Alex', content: '## Design\n\n' + 'x'.repeat(70000) };
const second = { id: 'second', sender_name: 'Bob', content: '  code\n' };

test('selected excerpt preserves indentation and excludes surrounding text', () => {
  assert.deepEqual(draftFromMessages([first], '  if x:\n    foo()\n'), {
    title: 'if x:', body: '  if x:\n    foo()\n', message_id: 'first',
  });
});

test('full message retains Markdown and long content without the quote limit', () => {
  assert.deepEqual(draftFromMessages([first]), { title: 'Design', body: first.content, message_id: 'first' });
  const emoji = '🌱'.repeat(50);
  assert.equal(draftFromMessages([{ ...first, content: emoji }]).title, '🌱'.repeat(48));
});

test('multiple messages include speakers in order and link to the first message', () => {
  assert.deepEqual(draftFromMessages([first, second]), {
    title: 'Design', message_id: 'first', body: 'Alex\n' + first.content + '\n\nBob\n  code\n',
  });
});
