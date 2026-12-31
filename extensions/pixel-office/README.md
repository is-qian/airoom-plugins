# Pixel Office

**English** · [简体中文](README_zh.md)

Install and enable **Pixel Office** in **Extensions** on Linux x86_64 or Apple Silicon. It works independently of Desktop Pet and makes no model calls.

<img src="https://raw.githubusercontent.com/is-qian/airoom/main/docs/screenshots/pixel-office-en.png" width="464" alt="Sample team in two meetings, with unread DMs from May and Finn">

## Find a teammate

See all employees in the current project on one scrollable floor plan. Glass partitions separate the groups, with a hanging sign for each area's name and headcount. Unassigned employees share the Ungrouped area. Hover over a shortened name to read it in full. Select a desk to see the employee's status or open their private chat. Switching rooms preserves the selection.

The office opens in dark mode by default. Use the moon or sun in the header to switch between the dark and original light palettes. The client remembers your choice across projects when local storage is available. Both themes follow local time outside the window.

A red pixel bubble with an envelope follows each employee with unread private messages. It gently pulses until the chat is read and stays still with reduced motion. Hover over the employee for the exact count. Click **Chat** to reply to the selected person. The unread button shows the project total and opens the selected employee's unread chat, or the first unread chat in roster order. The host clears the bubble when you read the chat. Group messages and approval requests are counted separately.

Widen the sidebar to fit more desks per row. The floor uses four columns at 400 pixels of available map width and adds a column for every additional 100 pixels. Below 400 pixels, the whole map scales down with three columns.

## Meetings

Two meeting rooms sit side by side at the top of the floor. When work starts in a group, members walk along the right aisle to their meeting room. They walk back to their desks after dismissal and can change direction if a new task arrives en route. Select a moving employee to see their status or open a private chat. Four people sit on each side of a long table running from the chalkboard toward the door. Additional participants stand in rows at the foot of the table. The chalkboard shows the group name. Speech bubbles mark employees working in that group. Selecting a participant works just like selecting a desk.

Meetings stay open through pauses. A private task for any participant or a new meeting with a shared member clears the old room. Opening a chat alone has no effect. The two groups with the most recent task starts have priority. Other groups can take a free room later. Only the display changes. No chats or tasks are stopped.

On hosts that provide group BMAD actions, an amber exclamation bubble lights up the chalkboard when a task needs a decision, reply, acceptance, rework or help with a blocker. Click the board or a footer entry to open that group's task. The footer includes groups without a visible meeting. Reading chat leaves the reminder in place until the task no longer needs attention.

Local time controls the view outside. Dawn starts at 05:00, day at 08:00, dusk at 17:00 and night at 19:00. Reduced motion skips walking and idle animations while keeping the view current.

## Build from source

[Manifest](plugin.toml) · [Process](backend/src/main.rs) · [Panel](frontend/src/index.tsx)

From the repository root, run `./plugin deps pixel-office`, `./plugin test pixel-office` and `./plugin pack pixel-office`.
