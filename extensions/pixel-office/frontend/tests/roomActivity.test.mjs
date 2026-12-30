import test from 'node:test';
import assert from 'node:assert/strict';
import { projectOffice } from '../src/roomActivity.ts';
const agents = ['a', 'b', 'c'].map((id) => ({
  id, name: id, role: 'dev', system_prompt: 'private', dm_room_id: 'dm-' + id,
}));
test('only unread private messages follow the employee, independently of approvals and meetings', () => {
  const meetings = [{ name: 'Sync', memberIds: ['a', 'b'], speakerIds: ['a'] }];
  const rooms = { ws: { 'dm-b': { chats: 0 } } };
  const roster = () => projectOffice({ agents }, { a: 'thinking', b: 'waiting_approval' }, meetings, rooms.ws);
  assert.deepEqual(roster().team.map(a => a.unread), [undefined, undefined, undefined]);
  rooms.ws['dm-a'] = { chats: 2 };
  assert.deepEqual(roster().team[0], { id: 'a', name: 'a', role: 'dev', groupId: null, mood: 'busy', unread: 2 });
  assert.equal(roster().team[1].mood, 'waiting');
  assert.equal(roster().meetings, meetings);
  delete rooms.ws['dm-a'];
  assert.equal(roster().team[0].unread, undefined);
});
