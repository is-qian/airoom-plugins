import assert from 'node:assert/strict';
import test from 'node:test';
import { meetingLayout, officeAreas, officeLayout, roomWidth, unreadInbox, windowTime } from '../src/office.ts';

test('unread private chats prioritize the selected employee and clear only on host updates', () => {
  const a = { id: 'a', unread: 105 }, b = { id: 'b', unread: 2 }, c = { id: 'c' };
  const team = [a, b, c];
  assert.deepEqual(unreadInbox(team, c), { total: 107, next: a });
  assert.deepEqual(unreadInbox(team, b), { total: 107, next: b });
  b.unread = 0;
  assert.deepEqual(unreadInbox(team, b), { total: 105, next: a });
  assert.deepEqual(unreadInbox([b, c]), { total: 0, next: undefined });
});

test('the floor scales uniformly below four columns and expands at each breakpoint', () => {
  const base = officeLayout(399);
  for (const width of [0, 180, 207, 300, 360, 399.99]) {
    const layout = officeLayout(width);
    assert.equal(layout.columns, 3);
    assert.equal(layout.width, base.width);
    assert.equal(layout.inset, base.inset);
    for (let i = 0; i < 3; i++) assert.equal(layout.deskX(i), base.deskX(i));
  }
  for (let expected = 4; expected <= 32; expected++) {
    const width = expected * 100;
    assert.equal(officeLayout(width - 0.01).columns, expected - 1);
    const { columns, deskX, inset, width: pixels } = officeLayout(width);
    assert.equal(columns, expected);
    assert.equal(pixels, 2 * (roomWidth + 2 * inset));
    assert.ok(deskX(0) >= 35 && deskX(columns - 1) <= pixels - 35);
    for (let i = 1; i < columns; i++) assert.ok(deskX(i) - deskX(i - 1) >= 60);
  }
});

test('resizing reflows each group in order and preserves seats for meeting participants', () => {
  const groups = [{ id: 'a', name: 'A' }, { id: 'b', name: 'B' }];
  const team = Array.from({ length: 151 }, (_, i) => ({ id: String(i), groupId: i < 12 ? 'a' : null }));
  const { away } = meetingLayout(team, [{ memberIds: ['4', '11', '150'] }]);
  for (const width of [207, 405, 527, 600, 667, 800, 1000, 1600, 420, 250]) {
    const { columns } = officeLayout(width);
    const areas = officeAreas(team, groups, columns);
    assert.deepEqual(areas.map(a => a.count), [12, 0, 139]);
    for (const area of areas) {
      assert.equal(area.rows.length, Math.ceil(area.count / columns));
      assert.equal(area.rows[0]?.length ?? 0, Math.min(area.count, columns));
      assert.ok(area.rows.every(row => row.length <= columns));
    }
    assert.deepEqual(areas.flatMap(area => area.rows.flat()), team);
    assert.ok(away.has(areas[0].rows[Math.floor(4 / columns)][4 % columns].id));
    assert.equal(areas[2].rows.at(-1).at(-1).id, '150');
  }
});

test('desks continue past six without dropping or repeating employees', () => {
  for (const count of [0, 1, 3, 6, 7, 151]) {
    const team = Array.from({ length: count }, (_, i) => ({ id: String(i) }));
    const areas = officeAreas(team, []);
    assert.equal(areas.length, 1);
    assert.equal(areas[0].count, count);
    assert.equal(areas[0].rows.length, Math.ceil(count / 3));
    assert.deepEqual(areas[0].rows.flat(), team);
  }
});

test('group order and empty offices survive regrouping and deleted groups', () => {
  const groups = [{ id: 'b', name: 'B' }, { id: 'a', name: 'A' }];
  const team = [
    { id: '1', groupId: 'a' }, { id: '2', groupId: 'gone' },
    { id: '3', groupId: null }, { id: '4', groupId: 'a' },
  ];
  const layout = () => officeAreas(team, groups).map(({ group, rows }) =>
    [group?.name, rows.flat().map(member => member.id)]);
  assert.deepEqual(layout(), [['B', []], ['A', ['1', '4']], [undefined, ['2', '3']]]);
  team[1].groupId = 'b';
  team[2].groupId = 'a';
  assert.deepEqual(layout(), [['B', ['2']], ['A', ['1', '3', '4']]]);
  groups.pop();
  assert.deepEqual(layout(), [['B', ['2']], [undefined, ['1', '3', '4']]]);
});

const local = (hour, minute = 0) => windowTime(new Date(2026, 5, 1, hour, minute));
test('window changes at local time boundaries with motion continuing across midnight', () => {
  for (const [hour, before, after] of [
    [5, 'night', 'dawn'], [8, 'dawn', 'day'], [17, 'day', 'dusk'], [19, 'dusk', 'night'],
  ]) {
    assert.equal(local(hour - 1, 59).phase, before);
    assert.equal(local(hour).phase, after);
  }
  assert.equal(local(5).progress, 0);
  assert.equal(local(12).progress, 0.5);
  assert.equal(local(19).progress, 0);
  assert.equal(local(0).progress, 0.5);
  assert.ok(local(23, 59).progress < local(0).progress);
  assert.ok(local(0).progress < local(0, 1).progress);
});

test('each room seats eight and keeps every extra person visible in the aisle', () => {
  for (const count of [0, 1, 7, 8, 9, 10, 11, 12, 13, 151]) {
    const team = Array.from({ length: count * 2 + 1 }, (_, i) => ({ id: String(i) }));
    const meetings = [0, 1].map(i => ({
      name: String(i),
      memberIds: team.slice(i * count, (i + 1) * count).map(m => m.id),
      speakerIds: [String(i * count), String((i + 1) * count - 1)],
    }));
    const { rooms, away, height } = meetingLayout(team, meetings);
    assert.equal(rooms.length, 2);
    assert.equal(away.size, count * 2);
    assert.equal(away.has(String(count * 2)), false);
    for (const { people } of rooms) {
      const positions = new Set();
      assert.equal(people.filter(a => !a.standing).length, Math.min(count, 8));
      assert.equal(people.filter(a => a.standing).length, Math.max(0, count - 8));
      assert.equal(people.filter(a => a.speaking).length, Math.min(count, 2));
      for (const { x, y } of people) {
        assert.ok(x >= 17 && x + 17 <= roomWidth && y + 34 <= height - 7);
        positions.add(x + ',' + y);
      }
      assert.equal(positions.size, count);
      for (const [i, person] of people.entries()) {
        for (const other of people.slice(i + 1)) {
          assert.ok(Math.abs(person.x - other.x) >= 34 || Math.abs(person.y - other.y) >= 40);
        }
      }
    }
  }
});

test('a meeting never duplicates attendees and their original desk positions survive dismissal', () => {
  const team = ['a', 'b', 'c'].map(id => ({ id, mood: 'busy' }));
  const original = officeAreas(team, []);
  const data = { name: 'Design', memberIds: ['a', 'b', 'b', 'removed'], speakerIds: ['b'] };
  const { rooms, away } = meetingLayout(team, [data, { ...data, memberIds: ['a', 'c'] }]);
  assert.deepEqual(rooms.map(r => r.people.map(a => a.member.id)), [['a', 'b'], ['c']]);
  assert.deepEqual(rooms[0].people.map(a => a.speaking), [false, true]);
  assert.equal(away.size, 3);
  assert.equal(meetingLayout(team, [null, null]).away.size, 0);
  assert.deepEqual(officeAreas(team, []), original);
});

test('each vertical table has four facing pairs and fills the middle first', () => {
  const team = Array.from({ length: 16 }, (_, i) => ({ id: String(i) }));
  const { rooms } = meetingLayout(team, [0, 8].map(start => ({
    memberIds: team.slice(start, start + 8).map(m => m.id),
  })));
  for (const { people } of rooms) {
    const rows = [...new Set(people.map(p => p.y))].sort((a, b) => a - b);
    assert.equal(rows.length, 4);
    for (const y of rows) {
      const pair = people.filter(p => p.y === y);
      assert.equal(pair.length, 2);
      assert.ok(pair[0].x < roomWidth / 2 && pair[1].x > roomWidth / 2);
    }
    assert.deepEqual(people.slice(0, 4).map(p => p.y), [rows[1], rows[1], rows[2], rows[2]]);
  }
});

test('standing rows below either table extend the shared floor without moving the seats', () => {
  const team = Array.from({ length: 24 }, (_, i) => ({ id: String(i) }));
  const layout = (a, b) => meetingLayout(team, [a, b].map((count, index) => ({
    memberIds: team.slice(index * 12, index * 12 + count).map(m => m.id),
  })));
  const full = layout(8, 8);
  const extra = layout(9, 8);
  assert.ok(extra.height > full.height);
  assert.equal(extra.height, layout(8, 9).height);
  assert.equal(extra.height, layout(11, 11).height);
  assert.ok(layout(11, 12).height > extra.height);
  assert.deepEqual(extra.rooms[1], full.rooms[1]);
  assert.deepEqual(extra.rooms[0].people.slice(0, 8), full.rooms[0].people);
  const lastSeat = Math.max(...full.rooms[0].people.map(p => p.y));
  for (const room of layout(12, 12).rooms) {
    assert.ok(room.people.slice(8).every(p => p.y > lastSeat && p.standing));
  }
});
