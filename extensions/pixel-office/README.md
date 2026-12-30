# Pixel Office

See all employees in the current project on one scrollable floor plan. Glass partitions separate the groups, with a hanging sign for each area's name and headcount. Unassigned employees share the Ungrouped area. Hover over a shortened name to read it in full. Select a desk to see the employee's status or open their private chat. Switching rooms preserves the selection.

Widen the sidebar to fit more desks per row. The floor uses four columns at 400 pixels of available map width and adds a column for every additional 100 pixels. Below 400 pixels, the whole map scales down with three columns.

Two meeting rooms sit side by side at the top of the floor. Starting work in a group brings its members to the table. Four people sit on each side of a long table running from the chalkboard toward the door. Additional participants stand in rows at the foot of the table. The chalkboard shows the group name. Speech bubbles mark employees working in that group. Selecting a participant works just like selecting a desk.

Meetings stay open through pauses. A private task for any participant or a new meeting with a shared member clears the old room. Opening a chat alone has no effect. The two groups with the most recent task starts have priority. Other groups can take a free room later. Only the display changes. No chats or tasks are stopped.

Local time controls the view outside. Dawn starts at 05:00, day at 08:00, dusk at 17:00 and night at 19:00. Reduced motion stops the sprite animation while keeping the view current.

Pixel Office 1.0.1 uses the host’s project roster and groups to display the entire team. Conference rooms require the host’s meeting feed. Older hosts still show the roster they supply.

[Manifest](plugin.toml) · [Process](backend/src/main.rs) · [Panel](frontend/src/index.tsx)

From the repository root, run `./plugin test pixel-office` and `./plugin pack pixel-office`.
