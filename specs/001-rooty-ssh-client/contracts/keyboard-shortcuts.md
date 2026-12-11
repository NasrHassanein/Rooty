# Contract: Keyboard Shortcuts & UI Actions

Implements FR-010a, FR-010b, FR-010f, FR-008a, FR-032, FR-034. Owner: `rooty-app`
(actions), `rooty-settings` (keymap file). Entity: [data-model.md](../data-model.md) `Keymap`.

**Rule (Windows/Linux)**: every Rooty modifier shortcut uses **Ctrl+Shift** (optionally +Alt),
everywhere in the app. Plain `Ctrl+<key>` is never bound by Rooty and always reaches the
terminal (e.g. Ctrl+R history search, Ctrl+W delete word, Ctrl+K kill line). Only exception:
`Ctrl+Tab` / `Ctrl+Shift+Tab` for tab switching.

**Rule (macOS)**: shortcuts use Cmd; standard system shortcuts (Cmd+M minimize, Cmd+H hide,
Cmd+Tab, Cmd+Space) are never overridden.

Every action is a named GPUI action, reachable from the menu bar and the command palette.
All Windows/Linux combinations below are unique (no two actions share a key).

| Action ID | macOS | Windows / Linux | Behaviour |
|-----------|-------|-----------------|-----------|
| `host_switcher::Toggle` | `Cmd+K` | `Ctrl+Shift+K` | Fuzzy host search; Enter connects |
| `command_palette::Toggle` | `Cmd+Shift+P` | `Ctrl+Shift+P` | All actions by name |
| `hosts::Focus` | `Cmd+1` | `Ctrl+Shift+1` | Focus host overview |
| `workspace::CycleFocus` | `Cmd+Shift+E` | `Ctrl+Shift+E` | Cycle focus: notice area (if any) → host overview → tab bar → active terminal (works inside a terminal; FR-010a) |
| `metrics::AnnounceSummary` | `Cmd+Shift+H` | `Ctrl+Shift+H` | Screen-reader status summary: counts per host state, names hosts not OK (FR-010b) |
| `hosts::Search` | `Cmd+F` | `Ctrl+Shift+F` | Focus search box |
| `hosts::ToggleView` | `Cmd+L` | `Ctrl+Shift+L` | Cards ↔ list |
| `hosts::CycleGrouping` | `Cmd+G` | `Ctrl+Shift+G` | None → Tags → Domain |
| `hosts::Connect` | `Enter` on focused host | `Enter` on focused host | New session tab |
| `hosts::EditTags` | `Cmd+Shift+T` | `Ctrl+Shift+T` | Tag editor for focused host |
| `hosts::ToggleMetrics` | `Cmd+Shift+M` | `Ctrl+Shift+M` | Enable/disable metrics for focused host |
| `metrics::TogglePause` | `Cmd+Option+Shift+M` | `Ctrl+Shift+Alt+M` | Pause/resume all probes (FR-024) |
| `groups::ToggleCollapse` | `Space` / `←` / `→` on group header | same | Collapse/expand |
| `tabs::Next` / `tabs::Prev` | `Ctrl+Tab` / `Ctrl+Shift+Tab` | same | Switch tabs |
| `tabs::Close` | `Cmd+W` | `Ctrl+Shift+W` | Close tab (confirm if connected) |
| `tabs::Reconnect` | `Cmd+R` | `Ctrl+Shift+R` | Reconnect a disconnected tab |
| `terminal::Copy` | `Cmd+C` | `Ctrl+Shift+C` | Copy selection |
| `terminal::Paste` | `Cmd+V` | `Ctrl+Shift+V` | Paste |
| `app::Settings` | `Cmd+,` | `Ctrl+Shift+,` | Settings |
| `app::Quit` | `Cmd+Q` | `Ctrl+Shift+Q` | Quit (confirm if sessions open) |
| `app::ShowWelcome` | — (Help menu) | — (Help menu) | Reopen the welcome panel (FR-032) |
| `app::OpenLogFolder` | — (Help menu) | — (Help menu) | Open log location (FR-029) |
| `notices::Activate` | `Enter` on focused notice | same | Run the notice's action (e.g. "Show details", "Restart now") |
| `notices::Dismiss` | `Delete` / `Backspace` on focused notice | same | Dismiss (dismissible notices only, FR-034) |
| `list::SortByColumn` | `Enter` / `Space` on focused column header | same | Sort by column; again reverses (FR-008a) |
| `terminal::ReviewMode` | `Cmd+Shift+U` | `Ctrl+Shift+U` | Line-by-line review of screen and scrollback for screen readers (FR-010d) |

Unmodified navigation keys (`Enter`, `Space`, arrows, `Esc`, `Tab`) act on the focused
overview element only; inside a focused terminal they are always sent to the terminal.

Focus order is visual reading order; every focusable element shows a visible focus ring.

## Remapping & keymap files (spec FR-010f)

User overrides live in `<config dir>/keymap.toml`; only changed actions are stored.

```toml
schema_version = 1
preset = "default"          # "default" | "windows-terminal" | "gnome-terminal" | "iterm2"

[bindings]
"host_switcher::Toggle" = { macos = "Cmd+P", other = "Ctrl+Shift+Space" }
"tabs::Close" = { other = "Ctrl+Shift+F4" }
```

Validation on save and import: key syntax parses; action ID exists; Windows/Linux binding
includes Shift (or is a bare navigation key in a non-terminal context); macOS binding does not
override a system shortcut; `workspace::CycleFocus` and `hosts::Focus` must remain bound.
Export writes the same format with all effective bindings. Import: invalid or unknown entries
are skipped and listed; the rest are applied. Duplicates produce a warning naming the other
action.

## Presets (FR-010f)

A preset changes only the actions below; everything else keeps the default table. Plain
Ctrl+key bindings of the original terminals are adapted to Ctrl+Shift.

| Action | Windows Terminal | GNOME Terminal | iTerm2 (macOS) |
|--------|------------------|----------------|----------------|
| `host_switcher::Toggle` (≈ new tab) | `Ctrl+Shift+T` | `Ctrl+Shift+T` | `Cmd+T` |
| `hosts::EditTags` (moved) | `Ctrl+Shift+Alt+T` | `Ctrl+Shift+Alt+T` | `Cmd+Option+T` |
| `tabs::Close` | `Ctrl+Shift+W` | `Ctrl+Shift+W` | `Cmd+W` |
| `tabs::Next` | `Ctrl+Tab` | `Ctrl+Shift+PageDown` | `Cmd+Shift+]` |
| `tabs::Prev` | `Ctrl+Shift+Tab` | `Ctrl+Shift+PageUp` | `Cmd+Shift+[` |
| `hosts::Search` | `Ctrl+Shift+F` | `Ctrl+Shift+F` | `Cmd+F` |
| `command_palette::Toggle` | `Ctrl+Shift+P` | `Ctrl+Shift+P` | `Cmd+Shift+O` |
| `terminal::Copy` / `Paste` | `Ctrl+Shift+C` / `V` | `Ctrl+Shift+C` / `V` | `Cmd+C` / `V` |

On macOS the Windows Terminal and GNOME presets map Ctrl+Shift to Cmd; on Windows/Linux the
iTerm2 preset maps Cmd to Ctrl+Shift.

