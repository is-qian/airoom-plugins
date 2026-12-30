import type { Mood } from '@airoom/roomies-ui';

export type Member = { id: string; name: string; role: string; mood: Mood; groupId?: string | null; unread?: number };

export function unreadInbox(team: Member[], selected?: Member) {
  let total = 0;
  let next: Member | undefined;
  for (const member of team) {
    if (!member.unread) continue;
    total += member.unread;
    if (!next || member === selected) next = member;
  }
  return { total, next };
}
export type Group = { id: string; name: string };
const minColumns = 3;
const columnWidth = 100;
export const roomWidth = 111;

export function officeLayout(availableWidth: number) {
  const columns = Math.max(minColumns, Math.floor(availableWidth / columnWidth));
  // Freeze the entire floor at the three-column breakpoint so it scales as one image.
  const displayWidth = Math.max(availableWidth, (minColumns + 1) * columnWidth);
  const inset = Math.round((displayWidth / 1.5 - roomWidth * 2) / 4);
  const width = (roomWidth + inset * 2) * 2;
  const pitch = (width - 18) / columns;
  const deskX = (column: number) => Math.round(9 + (column + 0.5) * pitch);
  return { columns, width, inset, deskX };
}

export type OfficeLayout = ReturnType<typeof officeLayout>;
type Area = { group: Group | null; rows: Member[][]; count: number };

export function officeAreas(team: Member[], groups: Group[], columns = minColumns): Area[] {
  const areas = new Map<string, Area>();
  for (const group of groups) areas.set(group.id, { group, rows: [], count: 0 });
  const common: Area = { group: null, rows: [], count: 0 };
  for (const member of team) {
    const area = areas.get(member.groupId ?? '') ?? common;
    if (area.count % columns === 0) area.rows.push([]);
    area.rows[area.rows.length - 1].push(member);
    area.count++;
  }
  const result = [...areas.values()];
  if (common.count || !result.length) result.push(common);
  return result;
}

export function windowTime(now: Date) {
  const minutes = now.getHours() * 60 + now.getMinutes();
  const hour = minutes / 60;
  const phase = hour < 5 || hour >= 19 ? 'night' : hour < 8 ? 'dawn' : hour < 17 ? 'day' : 'dusk';
  const progress = phase === 'night' ? ((hour + 5) % 24) / 10 : (hour - 5) / 14;
  return { phase, progress } as const;
}

export type Meeting = { name: string; memberIds: string[]; speakerIds: string[] };
export const seatColumns = [22, 88];
export const seatRows = [50, 95, 140, 185];
const rowHeight = 45;
export const baseHeight = 233;
const standingRows = [[55], seatColumns, [21, 55, 89]];
const capacity = standingRows.length;
const rowOrder = [1, 2, 0, 3];
const seats = seatColumns.length * seatRows.length;

export type Attendee = {
  member: Member;
  x: number;
  y: number;
  standing: boolean;
  speaking: boolean;
};

function meetingPosition(index: number, count: number) {
  if (index < seats) {
    const row = rowOrder[Math.floor(index / seatColumns.length)];
    return { x: seatColumns[index % seatColumns.length], y: seatRows[row] };
  }
  const extra = index - seats;
  const row = Math.floor(extra / capacity);
  const inRow = Math.min(capacity, count - seats - row * capacity);
  const x = standingRows[inRow - 1][extra % capacity];
  return { x, y: baseHeight + row * rowHeight };
}

export function meetingLayout(team: Member[], meetings: (Meeting | null)[]) {
  const available = new Map(team.map(member => [member.id, member]));
  const away = new Set<string>();
  const rooms = [0, 1].map(index => {
    const meeting = meetings[index];
    const speakers = new Set(meeting?.speakerIds);
    const members: Member[] = [];
    for (const id of meeting?.memberIds ?? []) {
      const member = available.get(id);
      if (!member || away.has(id)) continue;
      away.add(id);
      members.push(member);
    }
    const people = members.map((member, i): Attendee => ({
      member, ...meetingPosition(i, members.length), standing: i >= seats, speaking: speakers.has(member.id),
    }));
    return { name: meeting?.name, people };
  });
  const extra = Math.max(0, ...rooms.map(room => room.people.length - seats));
  const height = baseHeight + Math.ceil(extra / capacity) * rowHeight;
  return { rooms, away, height };
}
