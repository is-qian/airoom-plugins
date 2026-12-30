import test from 'node:test';
import assert from 'node:assert/strict';
import { countsFor, frame, pose, priority, Reactions } from '../src/motion.ts';
import motion from '../../assets/motion.json' with { type: 'json' };
import art from '../../assets/kitten.json' with { type: 'json' };

test('each alert raises its own two-character sign in the right paw', () => {
  const labels = {
    waiting: '审批', error: '错误', task: '待办', dm: '私聊', group: '群聊', message: '消息',
  };
  for (const id of priority) {
    const { tracks, duration } = motion.clips[id];
    const signs = Object.keys(tracks).filter((part) => part.startsWith('sign'));
    assert.equal(signs.length, 1);
    const sign = signs[0];
    assert.ok(art.effects[sign].includes('<title>' + labels[id] + '</title>'));
    assert.equal(pose(tracks[sign], 0)[5], 0);
    assert.equal(pose(tracks[sign], duration)[5], 0);
    for (const t of [0.8, 1, 1.5, 1.8]) {
      const [x, y, turn, sx, sy, alpha] = pose(tracks[sign], t);
      const [px, py] = pose(tracks.handR, t);
      assert.ok(Math.hypot(px - x, py - y) < 2);
      assert.ok(x > 45 && y < -55 && Math.abs(turn) < 2);
      assert.deepEqual([sx, sy, alpha], [1, 1, 1]);
    }
  }
});

test('each category plays a distinct clip once until the count rises', () => {
  const r = new Reactions();
  for (const key of priority) {
    r.notify({ [key]: 2 }, false, 0);
    assert.equal(r.action, key);
    r.notify({ [key]: 2 }, false, 200);
    assert.equal(r.tick(3000), null);
    r.notify({ [key]: 3 }, false, 3100);
    assert.equal(r.action, key);
    r.notify({}, false, 3200);
    assert.equal(r.action, null);
  }
});

test('new mail wakes a nap but old queued items do not', () => {
  const r = new Reactions();
  r.notify({ dm: 1, waiting: 2, group: 3 }, false, 0);
  assert.equal(r.action, 'waiting');
  r.play('sleep', 120);
  assert.equal(r.tick(2000), 'sleep');
  r.notify({ dm: 2, waiting: 2, group: 3 }, false, 2100);
  assert.equal(r.action, 'dm');
  assert.equal(r.tick(5000), null);
});

test('keep play visible, coalesce bursts, drop read messages, prioritize approval', () => {
  const r = new Reactions();
  r.play('toy', 0);
  r.notify({ group: 1, dm: 2, waiting: 1 }, false, 210);
  r.notify({ group: 10, waiting: 1 }, false, 300);
  assert.equal(r.tick(1000), 'toy');
  assert.equal(r.tick(2800), 'waiting');
  assert.equal(r.tick(5400), 'group');
  assert.equal(r.tick(8300), null);
});

test('quiet, disabled alerts and legacy hosts', () => {
  assert.deepEqual(countsFor(undefined, true, true), { waiting: 1 });
  assert.deepEqual(countsFor({ dm: 1 }, true, false), {});
  const r = new Reactions();
  r.notify({ error: 4 }, true, 0);
  r.notify({ error: 4 }, false, 1000);
  assert.equal(r.action, null);
  assert.deepEqual(frame(null, 9.5, 9.5, false, true), ['rest', 0]);
  assert.deepEqual(frame(null, 9.5, 9.5, false, false), ['wash', 0.5]);
  assert.deepEqual(frame(null, 28.5, 28.5, false, false), ['stretch', 0.5]);
  assert.equal(frame(null, 9.5, 9.5, true, false)[0], 'busy');
});

test('smooth step and uniform scaling use the same defaults as GTK', () => {
  const keys = [[0], [1, 20, 14, 90, 1.5]];
  assert.deepEqual(pose(keys, 0.5), [10, 7, 45, 1.25, 1.25, 1]);
  assert.deepEqual(pose(keys, 0.25), [3.125, 2.1875, 14.0625, 1.078125, 1.078125, 1]);
  for (const clip of Object.values(motion.clips)) {
    for (const keys of Object.values(clip.tracks))
      assert.ok(keys.every(([t], i) => t >= 0 && t <= clip.duration && (!i || keys[i - 1][0] < t)));
  }
});

test('new cat enters before queued alerts and quiet mode skips the handoff', () => {
  const r = new Reactions();
  r.play('depart', 0);
  r.notify({ dm: 1 }, false, 800);
  assert.equal(r.tick(1000), 'depart');
  assert.equal(r.tick(1200), 'arrive');
  assert.equal(r.tick(2600), 'dm');
  r.play('depart', 3000);
  r.notify({}, true, 3100);
  assert.equal(r.action, null);
});

test('the same box hides both cats at the moment of the swap', () => {
  const { depart, arrive } = motion.clips;
  for (const part of ['boxBack', 'boxFront', 'shadow', 'actor']) {
    assert.deepEqual(pose(depart.tracks[part], depart.duration), pose(arrive.tracks[part], 0));
  }
  assert.equal(pose(depart.tracks.boxFront, 0)[5], 0);
  assert.equal(pose(arrive.tracks.boxFront, arrive.duration)[5], 0);
  assert.deepEqual(pose(arrive.tracks.actor, arrive.duration), [0, 0, 0, 1, 1, 1]);
});
