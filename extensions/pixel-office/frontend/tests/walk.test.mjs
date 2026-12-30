import assert from 'node:assert/strict';
import test from 'node:test';
import { meetingLayout, officeAreas, officeLayout } from '../src/office.ts';
import { aisleX, updateWalks, walkFrame, walkMap, windowHeight } from '../src/walk.ts';

const team = Array.from({ length: 151 }, (_, i) => ({ id: String(i) }));
const groups = [{ id: 'empty', name: 'Empty' }];
function floor(a = [], b = [], width = 320, staff = team) {
  const layout = officeLayout(width);
  const { rooms, height } = meetingLayout(staff, [a, b].map(memberIds => ({ memberIds })));
  return { ...walkMap(layout, officeAreas(staff, groups, layout.columns), true, rooms), height };
}
const home = floor();
const left = floor(['3']);
const right = floor([], ['3']);
const move = (a, b, active = new Map(), now = 0) =>
  updateWalks(a, b, active, Math.max(a.height, b.height), now);
function point(floor, walk, now, id = '3', height = floor.height) {
  const { x, y } = walkFrame(floor, id, walk, height, now);
  return [x, y];
}

test('walking to a seat and back follows the same aisle, door and table edge in reverse', () => {
  for (const room of [left, right]) {
    const enter = move(home, room).get('3');
    const leave = move(room, home).get('3');
    const desk = home.desks.get('3');
    const bottom = windowHeight + room.height;
    assert.deepEqual(point(room, enter, 0), [desk.x, bottom + desk.y]);
    const door = Math.floor(room.layout.width * (room === left ? .25 : .75));
    assert.deepEqual(point(room, enter, enter.end), [door - 33, windowHeight + 117]);
    let throughDoor = false;
    for (let t = 0; t <= enter.end; t += 2) {
      const [x, y] = point(room, enter, t);
      const [rx, ry] = point(home, leave, leave.end - t);
      assert.ok(Math.abs(x - rx) + Math.abs(y - ry) <= 1);
      if (y === bottom) {
        assert.equal(x, door);
        throughDoor = true;
      }
      if (y === bottom + 50) assert.equal(x, aisleX(room.layout.width));
      if (y < windowHeight + 215) assert.ok(Math.abs(x - door) >= 33);
    }
    assert.ok(throughDoor);
  }
});

test('reversing before or after the junction or going to another room starts at the current pixel', () => {
  for (const [a, b] of [[home, left], [left, home], [left, right]]) {
    const active = move(a, b);
    const walk = active.get('3');
    for (const now of [100, walk.junction, walk.end - 180]) {
      for (const target of [home, left, right].filter(f => f !== b)) {
        const next = move(b, target, active, now).get('3');
        assert.deepEqual(point(target, next, now), point(b, walk, now));
        assert.deepEqual(point(target, next, next.end), point(target, move(b, target).get('3'), Infinity));
      }
    }
  }
});

test('speaker refresh and resize preserve the clock and retarget the new desk', () => {
  const returning = move(left, home);
  const large = floor([], [], 1000);
  const updated = move(home, large, returning, 300).get('3');
  assert.equal(updated.end, returning.get('3').end);
  const desk = large.desks.get('3');
  assert.deepEqual(point(large, updated, updated.end), [desk.x, windowHeight + large.height + desk.y]);
  assert.equal(move(home, large).size, 0);
  assert.equal(move(left, left).size, 0);
  assert.equal(move(left, floor([], [], 320, [])).size, 0);
  assert.equal(move(home, home, returning, 6000).size, 0);
});

test('a standing crowd uses the extended room on exit and reaches every desk within five seconds', () => {
  const full = floor(team.map(m => m.id));
  const exit = move(full, home);
  assert.equal(exit.size, team.length);
  for (const [id, walk] of exit) {
    const seat = full.destinations.get(id);
    const desk = home.desks.get(id);
    assert.deepEqual(point(home, walk, 0, id, full.height), [seat.x + home.layout.inset, windowHeight + seat.y + 22]);
    assert.deepEqual(point(home, walk, walk.end, id, full.height), [desk.x, windowHeight + full.height + desk.y]);
    assert.ok(walk.end <= 5000.01);
  }
});

test('a group spaces out at the door and delayed departures cancel immediately', () => {
  const room = floor(team.slice(0, 8).map(m => m.id));
  const active = move(room, home);
  const times = [...active.values()].map(w => w.junction).sort((a, b) => a - b);
  for (let i = 1; i < times.length; i++) assert.ok(times[i] - times[i - 1] >= 149);
  assert.equal(move(home, room, active, 0).size, 0);
});
