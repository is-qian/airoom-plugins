# Desktop Pet

**English** · [简体中文](README_zh.md)

Desktop Pet shows a cat on your local Linux desktop. It requires a Linux x86_64 host with GTK 3. Browser and SSH clients can open an interactive preview from Extensions.

<img src="https://raw.githubusercontent.com/is-qian/airoom/main/docs/screenshots/desktop-pet-en.png" width="464" alt="Sample approval badge while Ginger types on a laptop">

Install a compatible package in **Extensions**. If prompted, verify the source before selecting **Trust panel on this client**. Choose **Show on desktop** on the **Desktop Pet** card in **Extensions**. New hosts omit the separate sidebar tab. On older hosts use that tab for the same controls. Drag the cat to move it. Choose **Hide pet** to keep it hidden on the next launch.

The cat keeps typing while anyone is working across loaded projects, even when you switch rooms. Alerts briefly interrupt typing. When work and approvals overlap, the approval badge stays visible with alerts enabled.

[Manifest](plugin.toml) · [Process](backend/src/main.rs) · [Panel](frontend/src/index.tsx)

From the repository root, run `./plugin deps desktop-pet`, `./plugin test desktop-pet` and `./plugin pack desktop-pet`.

The floating cat requests always-on-top on every workspace without taking keyboard focus.
On Linux it prefers X11 (including XWayland) and falls back to native Wayland. A forced
`GDK_BACKEND=wayland` or a desktop without XWayland can limit stacking.

To check this on GNOME Wayland with XWayland, show the pet, maximize another app and
switch workspaces. Hide and show the pet again. The cat should remain above the app
and typing should still go to the app. Check the window hints after each show with
`xprop -id "$(wmctrl -l | awk '/airoom .* Roomies$/ {print $1; exit}')" _NET_WM_STATE _NET_WM_DESKTOP`. Expect
`_NET_WM_STATE_ABOVE` and desktop `4294967295` (all workspaces).

## Right-click menu

Right-click the cat to play, switch cats, change style, adjust size or preview six alerts. **Size → Custom** accepts any whole number from 90 to 280 pixels. Eye tracking, cursor following, reduced motion and alerts are separate switches.

**Background** defaults to **Transparent**. Choose **Time of day** for a round scene that changes at 05:00, 08:00, 17:00 and 19:00 local time, or select **Day** or **Night**.

## Motion and notifications

Drag the cat at least 5 pixels on the desktop. The paws dangle
and the cat swings with the pointer. On release the cat lands, resumes its activity
and plays any queued alerts that are still unread. Reduce motion allows repositioning
without the lift and landing.

Tap the face, paws or tail. Try the remaining interactions from the desktop context menu. **Preview alerts** works without new messages.
The floating window receives alert counts. Message text stays in airoom.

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

### Native Wayland windows on GNOME 50

XWayland can report the last pointer position from an X11 window while the pointer
moves over a native Wayland application. The optional [GNOME Shell extension](gnome/)
provides coordinates in this case. The pet window still needs XWayland. The extension
can read the global pointer, so review its source before enabling it.

1. Install the latest Desktop Pet release through airoom under
   `~/.airoom/plugins/desktop-pet/`.
2. From the plugin repository root run `gnome-extensions pack extensions/desktop-pet/gnome`
   or use the provided extension zip.
3. In the zip directory run `gnome-extensions install roomies-pointer@airoom.shell-extension.zip`.
   Save your work, sign out of GNOME and back in, then run
   `gnome-extensions enable roomies-pointer@airoom`.
4. Show the cat and enable **Follow cursor**. Move across a maximized native Wayland
   window, then across an X11 window. The cat should approach and stop short on both.

The extension checks the caller's executable and visible window. It returns pointer
coordinates, stage dimensions and a left/right button flag on request without
broadcasting or recording positions. Requests pause while hidden, in the context
menu, with reduced motion or with movement following off. Eye tracking alone uses
X11. Run `gnome-extensions disable roomies-pointer@airoom` to return to X11 tracking.

The extension card warns when following is limited to X11. Check the extension with `gnome-extensions info roomies-pointer@airoom`. To use airoom before signing out, quit it from the tray and launch it once with `GDK_BACKEND=x11 airoom`. This only affects that launch. Other native Wayland windows still need the extension.

### Restore

The local panel calls `restore` even when collapsed. Failed requests retry with
backoff. While visible, periodic restores also recover a lost worker. A successful
hidden response stops the checks until the next explicit show. The plugin remembers visibility,
the last settled position and menu preferences in the user configuration
directory under `airoom/desktop-pet.json`. Showing is opt-in. Explicitly hiding
the window clears that choice. Closing airoom preserves it. The first launch imports existing appearance and behavior settings. The panel must be enabled and trusted for startup restore.
Activity sync preserves menu selections. Counts and cursor coordinates are never saved.

Run the graphical lifecycle test on an isolated display from the repository root
with `xvfb-run -a cargo test -p airoom-plugin-desktop-pet --test lifecycle -- --include-ignored`.
