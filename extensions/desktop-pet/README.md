# Desktop Pet

**English** · [简体中文](README_zh.md)

Desktop Pet v1.1.1 shows a cat in the sidebar or on your local Linux desktop. It requires a Linux x86_64 host with GTK 3. Browser and SSH clients show the panel only.

Install a compatible package in **Extensions**. If prompted, verify the source before selecting **Trust panel on this client**. Open **Desktop Pet** and choose **Show on desktop**. Drag the cat to move it. Choose **Hide pet** to keep it hidden on the next launch.

With a compatible host, the cat keeps typing while anyone is working across loaded projects, even when you switch rooms. Alerts briefly interrupt typing. When work and approvals overlap, the approval badge stays visible with alerts enabled.

[Manifest](plugin.toml) · [Process](backend/src/main.rs) · [Panel](frontend/src/index.tsx)

From the repository root, run `./plugin test desktop-pet` and `./plugin pack desktop-pet`.

The floating cat requests always-on-top on every workspace without taking keyboard focus.
On Linux it prefers X11 (including XWayland) and falls back to native Wayland. A forced
`GDK_BACKEND=wayland` or a desktop without XWayland can limit stacking.

To check this on GNOME Wayland with XWayland, show the pet, maximize another app and
switch workspaces. Hide and show the pet again. The cat should remain above the app
and typing should still go to the app. Check the window hints after each show with
`xprop -id "$(wmctrl -l | awk '/airoom .* Roomies$/ {print $1; exit}')" _NET_WM_STATE _NET_WM_DESKTOP`. Expect
`_NET_WM_STATE_ABOVE` and desktop `4294967295` (all workspaces).

## Motion and notifications

Tap the face, paws or tail. Try the remaining interactions from the panel or the
desktop context menu. The panel's **Preview alerts** buttons also work offline.
The host sends optional counts only. A host with only `mood` still supports approval
and working states. Opening an inactive panel can replay outstanding notices.

| Count | Sign | Reaction |
| --- | --- | --- |
| waiting | 审批 | Nod twice |
| error | 错误 | Shake head and sweat |
| task | 待办 | Trace a check mark |
| dm | 私聊 | Tilt head and wink |
| group | 群聊 | Wave a paw |
| message | 消息 | Look up and twitch an ear |

Each sign rises into the upper right. Its two characters are SVG paths so the
panel and desktop use the same lettering without requiring a Chinese font.
While the sign is up, a matching badge hides and a different badge moves left.

The first outstanding category in this table owns the badge. Increases queue one
reaction per category. Reading cancels queued reactions. Explicit naps discard the
old queue. New events wake the cat. Reduce motion keeps the badge and shows still
poses for manual interactions. Disabling alerts hides the badge and automatic cues.

Switching cats uses one continuous box animation. The departing cat waves and jumps
inside. The next cat peeks out and springs up. The box hides the coat swap.

Both renderers read `assets/motion.json`. Parts are drawn in order with a pivot in
the 220-unit view box. A slash closes a transform group. Each track uses
`[seconds, dx, dy, degrees, scaleX, scaleY, opacity]`. Missing fields default to
zero translation and rotation, uniform unit scale and full opacity. Expressions
change at discrete times. The arms join each paw to its shoulder.

For a manual check, send a DM and group reply to rooms outside the focused pane,
then open those rooms. Verify the 私聊 and 群聊 signs appear and the badge clears.
Repeat with the panel collapsed and the desktop pet visible. With reduce motion
enabled, only the badge should change.

## Desktop preferences

Right-click the cat to switch between Ginger, Blueberry and Milk or enable
**Follow cursor**. Following is off by default and independent of eye tracking.
After a restore or a drag, the cat waits for deliberate pointer movement. It watches
first and stops short of the pointer. The initial gap excludes the stopping distance.
Try moving the pointer by different distances from the cat on a clear desktop.
For a 180 px window, the stopping distance is about 128 px.

| Gap in window widths | Travel | Reaction time |
| --- | --- | --- |
| Under 1.05 | Walk | 620 ms |
| 1.05 to under 1.85 | Trot | 360 ms |
| 1.85 to under 3.7 | Bicycle | 440 ms |
| 3.7 and above | Paper plane | 510 ms |

Motion under 7 px or a gap under 18 px does not start a trip.
The native renderer uses travel distance for paw contact, wheel and crank rotation
and the glide cycle. On a reversal the cat lands before turning. While moving, a small laptop marks
active work. Typing resumes at rest. Actions, dragging and menus pause pursuit. Reduce motion disables travel and
switches cats immediately. Movement and position restoration need X11 or XWayland.

The local panel calls `restore` even when collapsed. Failed requests retry with
backoff. While visible, periodic restores also recover a lost worker. A successful
hidden response stops the checks until the next explicit show. The plugin remembers visibility,
the last settled position, the cat and cursor following in the user configuration
directory under `airoom/desktop-pet.json`. Showing is opt-in. Explicitly hiding
the window clears that choice. Closing airoom preserves it. Other panel preferences
stay in client storage. The panel must be enabled and trusted for startup restore.
Activity sync preserves menu selections. Counts and cursor coordinates are never saved.

Run the graphical lifecycle test on an isolated display from the repository root
with `xvfb-run -a cargo test -p airoom-plugin-desktop-pet --test lifecycle -- --include-ignored`.
