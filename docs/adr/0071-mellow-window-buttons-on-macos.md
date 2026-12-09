# 0071. Mellow's window buttons on macOS

- Status: Accepted
- Date: 2026-12-09
- Amends: [ADR-0051](0051-gpui-desktop-client.md) (the desktop's window chrome)

## Context
On Linux and Windows the desktop window has Mellow's title band: the dusk ground up to the top edge, and Minimise, Maximise or Restore and Close as Soft Anime pebbles at its trailing end (DESIGN.md §4.2, Window chrome). macOS kept its own transparent title bar with the traffic lights on the left. The owner decided on 2026-12-09 that the window looks the same on every system: no traffic lights, Mellow's buttons on the right. This goes against macOS habits on purpose.

## Decision
- **Traffic lights hidden.** The window keeps `AppKit`'s titled frame with a transparent title bar and a full-size content view, so the system still draws its shadow and rounded corners and resizes it by its edges. The three standard buttons (`standardWindowButton`) are hidden each time the main window draws (`window_chrome::hide_system_window_buttons`); every resize, full-screen change and activation redraws it, and `AppKit` brings them back on its own after some of these. In full screen, where Mellow's band is not drawn, they are shown again: the system's title bar slides down with them, the only way out with the pointer (from review, 2026-12-09).
- **Mellow's band** is drawn as on Windows (`client_chrome_for`): 32 px, the buttons at its trailing end, hidden in full screen. Nothing is reserved on the left any more.
- **Maximise is `zoom:`**, not full screen. It fills the screen's visible area and toggles back, which is what Maximise and Restore mean on Windows and what its icons show; full screen would hide the band with its Restore button and move the window to its own Space. Full screen stays where it is used today (the media viewer, the call view) and with the system's Globe+F.
- **Moving and double clicks.** The band moves the window itself (`start_window_move` after 3 px) and the window owns its title bar's drags (`app_owns_titlebar_drag`), so `AppKit` neither drags from under a button nor zooms a second time on a double click. A double click does what the system's "Double-click a window's title bar to" setting asks (`titlebar_double_click`: zoom, fill, minimise or nothing). A right click opens nothing: macOS has no window menu.
- **Close** closes the window as the system's button did; Mellow keeps running in the background unless that setting is off (ADR-0056).
- The component gallery (a development window without a band) keeps the traffic lights and `AppKit`'s drag.

## Consequences
- The same band, buttons, names and keyboard order on the three systems; one test of the pure chrome logic covers macOS from any system.
- The green button's tiling menu (on hover or long press) is gone; the system's tiling shortcuts and Globe+F for full screen remain.
- A traffic light may show for at most one frame when `AppKit` recreates it, until the next draw hides it.
- `raw-window-handle` (already in the tree through GPUI) becomes a direct macOS dependency of `mellow-desktop`, to reach the `NSWindow`.

## Alternatives considered
- **No title bar** (`titlebar: None`): GPUI then drops the closable, miniaturizable and resizable styles, so the window could neither be minimised nor resized.
- **Moving the traffic lights off screen** (`traffic_light_position`): they would still take clicks and keyboard focus, and GPUI resets them in full screen.
- **Maximise as full screen**, as the green button does by default: the band, and with it Restore, would disappear on the first click.
