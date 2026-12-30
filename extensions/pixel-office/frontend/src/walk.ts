import type { meetingLayout, OfficeLayout, officeAreas } from './office';

export const windowHeight = 54;
export const hallHeight = 22;
export const partitionHeight = 45;
export const rowHeight = 72;
export const aisleX = (width: number) => width - 20;

type Point = { x: number; y: number };
type Seat = Point & { room: number };
type Place = Seat | null;
type Walk = { from: Place; to: Place; fraction: number; start: number; junction: number; end: number };

export function walkMap(layout: OfficeLayout, areas: ReturnType<typeof officeAreas>, grouped: boolean,
  rooms: ReturnType<typeof meetingLayout>['rooms']) {
  const desks = new Map<string, Point>();
  const destinations = new Map<string, Place>();
  let top = hallHeight;
  for (const area of areas) {
    if (grouped) top += partitionHeight;
    for (const row of area.rows) {
      row.forEach(({ id }, column) => {
        desks.set(id, { x: layout.deskX(column), y: top + 31 });
        destinations.set(id, null);
      });
      top += rowHeight;
    }
    if (!area.rows.length) top += rowHeight;
  }
  rooms.forEach(({ people }, room) => {
    for (const { member, x, y } of people) destinations.set(member.id, { room, x, y });
  });
  return { desks, destinations, layout };
}

type Floor = ReturnType<typeof walkMap>;

// All three paths meet outside room B. Distances are measured from that junction.
function path(floor: Floor, id: string, place: Place, height: number) {
  const { width, inset } = floor.layout;
  const points = [{ x: Math.floor(width * .75), y: 12 }];
  if (place) {
    const offset = place.room * width / 2 + inset;
    const x = offset + place.x;
    const y = place.y + 22 - height;
    const door = offset + 55;
    const turn = Math.max(224 - height, y + 10);
    const lane = x + Math.sign(place.x - 55) * 11;
    points.push({ x: door, y: 12 }, { x: door, y: turn }, { x: lane, y: turn }, { x: lane, y }, { x, y });
  } else {
    const desk = floor.desks.get(id)!;
    const x = aisleX(width);
    points.push({ x, y: 12 }, { x, y: desk.y - 25 }, { x: desk.x, y: desk.y - 25 }, desk);
  }
  const lengths = points.slice(1).map(({ x, y }, i) => Math.abs(x - points[i].x) + Math.abs(y - points[i].y));
  return { points, lengths, length: lengths.reduce((a, b) => a + b, 0) };
}

function progress(walk: Walk, now: number) {
  if (now < walk.junction) {
    const remaining = (walk.junction - Math.max(walk.start, now)) / (walk.junction - walk.start);
    return { place: walk.from, fraction: walk.fraction * remaining, direction: -1 };
  }
  return { place: walk.to, fraction: Math.min(1, (now - walk.junction) / (walk.end - walk.junction)), direction: 1 };
}

export function updateWalks(previous: Floor, floor: Floor, active: Map<string, Walk>, height: number, now: number) {
  const walks = new Map<string, Walk>();
  const departures: Walk[] = [];
  for (const [id, to] of floor.destinations) {
    const old = previous.destinations.get(id);
    if (old === undefined) continue;
    const walk = active.get(id);
    if (old?.room === to?.room) {
      if (walk && now < walk.end) walks.set(id, { ...walk, to });
      continue;
    }
    const { place: from, fraction } = walk ? progress(walk, now) : { place: old, fraction: 1 };
    const reversing = from?.room === to?.room;
    if (reversing && fraction >= 1) continue;
    const outward = path(floor, id, to, height).length;
    const inward = reversing ? -outward * fraction : path(floor, id, from, height).length * fraction;
    const speed = Math.max(.18, (inward + outward) / 3800);
    const junction = now + inward / speed;
    const next = { from, to, fraction, start: now, junction, end: junction + outward / speed };
    walks.set(id, next);
    if (!walk) departures.push(next);
  }
  // Space arrivals at the shared doorway, bounding the wait for very large teams.
  let nextSlot = now;
  for (const walk of departures.sort((a, b) => a.junction - b.junction)) {
    const delay = Math.min(1200, Math.max(0, nextSlot - walk.junction));
    walk.start += delay;
    walk.junction += delay;
    walk.end += delay;
    nextSlot = walk.junction + 150;
  }
  return walks;
}

export type Walks = ReturnType<typeof updateWalks>;

export function walkFrame(floor: Floor, id: string, walk: Walk, height: number, now: number) {
  const { place, fraction, direction } = progress(walk, Math.max(walk.start, now));
  const { points, lengths, length } = path(floor, id, place, height);
  let distance = fraction * length;
  let i = 0;
  while (i < lengths.length - 1 && distance >= lengths[i]) distance -= lengths[i++];
  const dx = Math.sign(points[i + 1].x - points[i].x);
  const dy = Math.sign(points[i + 1].y - points[i].y);
  return {
    x: points[i].x + Math.round(distance) * dx,
    y: windowHeight + height + points[i].y + Math.round(distance) * dy,
    dx: now < walk.start ? 0 : dx * direction, dy: now < walk.start ? 0 : dy * direction,
    step: Math.floor(Math.max(0, now - walk.start) / 90) % 4,
  };
}
