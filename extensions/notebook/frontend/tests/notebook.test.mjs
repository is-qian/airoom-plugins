import assert from 'node:assert/strict';
import test from 'node:test';
import { draftFromMessages, listNotes, noteFields } from '../src/notebook.ts';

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

test('the plugin validates titles while preserving body whitespace', () => {
  assert.equal(noteFields({ title: ' ', body: 'text' }), null);
  assert.equal(noteFields({ title: 'Title', body: '  ' }), null);
  assert.equal(noteFields({ title: '🌱'.repeat(161), body: 'x' }), null);
  assert.deepEqual(noteFields({ title: '  Title ', body: '  code\n' }), { title: 'Title', body: '  code\n' });
});

test('search pages use the generic record API and preserve revision and source', async () => {
  const offsets = [];
  const notes = await listNotes(async ({ action, query, offset }) => {
    assert.equal(action, 'list');
    assert.equal(query, 'test');
    offsets.push(offset);
    return { kind: 'list', more: offset === 0, records: [{
      id: String(offset), fields: { title: 'test', body: '🌱'.repeat(180) }, revision: 8, message_id: 'm',
    }] };
  }, 'test', () => true);
  assert.deepEqual(offsets, [0, 1]);
  assert.deepEqual(notes.map(n => n.id), ['0', '1']);
  assert.equal(notes[1].preview, '🌱'.repeat(150));
  assert.equal(notes[0].message_id, 'm');
  assert.equal(notes[0].revision, 8);
});
