# Rooty user interface text, English (United States). FR-010c: every string the user sees
# comes from this file; code refers to messages by id.

app-title = Rooty

## Notice area (FR-034)

notice-severity-error = Error
notice-severity-warning = Warning
notice-severity-info = Information
notice-dismiss = Dismiss
notice-openssh-missing = OpenSSH was not found or is older than version { $minimum }. Install OpenSSH to connect.
notice-host-key-changed = { $count ->
    [one] The host key of { $hosts } has changed. Do not connect until you have checked why.
   *[other] The host keys of { $count } hosts have changed: { $hosts }. Do not connect until you have checked why.
}
notice-reinstall-required = This copy of Rooty can no longer verify updates. Download and reinstall Rooty.
notice-metrics-slowed = Metrics are refreshed every { $actual } s instead of every { $configured } s because the hosts cannot all be collected in time. Rooty returns to the configured interval when it can.
notice-file-reset = { $file } could not be read and was reset. The old file was kept as { $kept }.
notice-files-need-review = A tag rename could not be undone in { $count } files. Review them before editing tags again.
notice-could-not-save = { $count ->
    [one] Could not save a Rooty file. Rooty keeps your changes and tries again.
   *[other] Could not save { $count } Rooty files. Rooty keeps your changes and tries again.
}
    .details = { $files }
notice-update-rolled-back = Rooty { $version } did not start, so the previous version was restored.
notice-update-ready = Rooty { $version } is ready. It will be used the next time Rooty starts.
notice-update-ready-restart = Restart now
notice-rejected-link = The link was not opened: { $reason }
notice-show-details = Show details

## Command palette (contracts/keyboard-shortcuts.md)

palette-placeholder = Type a command
palette-no-results = No matching commands
palette-unavailable = Not available here

## Action titles (command palette, menus, Keyboard Shortcuts settings)

action-host-switcher-toggle = Go to host…
action-command-palette-toggle = Show all commands
action-hosts-focus = Focus host overview
action-workspace-cyclefocus = Move focus to next area
action-metrics-announcesummary = Read host status summary
action-hosts-search = Search hosts
action-hosts-toggleview = Switch between cards and list
action-hosts-cyclegrouping = Change grouping
action-hosts-edittags = Edit tags of focused host
action-hosts-togglemetrics = Turn metrics on or off for focused host
action-metrics-togglepause = Pause or resume all metrics
action-tabs-next = Next tab
action-tabs-prev = Previous tab
action-tabs-close = Close tab
action-tabs-reconnect = Reconnect
action-terminal-copy = Copy
action-terminal-paste = Paste
action-terminal-reviewmode = Review terminal text line by line
action-app-settings = Settings
action-app-quit = Quit Rooty
action-app-showwelcome = Show welcome panel
action-app-openlogfolder = Open log folder

## Window and start-up

overview-region = Hosts
overview-loading = Loading hosts…
tab-bar-region = Open sessions
notice-area-region = Notices
palette-dialog = Commands
palette-shortcut = Shortcut: { $keys }
startup-other-session = Rooty is already running in another session of this account.
startup-not-responding = Rooty is already running but does not respond: { $reason }

## Config problems (FR-006): shown with file and line in the problems panel.
problems-title = { $count ->
    [one] 1 problem in the SSH config
   *[other] { $count } problems in the SSH config
}
problems-show = Show problems
problems-hide = Hide problems
problem-location = { $file }:{ $line }
problem-location-file = { $file }
problem-tag-too-long = Tag “{ $tag }” is longer than 64 characters and was ignored.
problem-unterminated-quote = The value of { $keyword } has a quote that is never closed; the line is ignored.
problem-unparseable = This line cannot be read and is ignored.
problem-unknown-keyword = Unknown keyword “{ $keyword }”; the line is ignored.
problem-missing-argument = { $keyword } needs a value.
problem-bad-value = “{ $value }” is not a valid value for { $keyword }.
problem-include-missing = No file matches Include “{ $file }”.
problem-include-cycle = Include of { $file } would include itself again; it is skipped.
problem-include-depth = Includes are nested more than 16 deep; { $file } is skipped.
problem-include-unreadable = { $file } cannot be read.
problem-tag-outside-host = Tag line outside a Host block is ignored.
problem-duplicate-alias = Host “{ $alias }” is already defined on line { $first_line }; this definition is not used.
problem-duplicate-alias-elsewhere = Host “{ $alias }” is already defined in { $first_file } on line { $first_line }; this definition is not used.
problem-config-unreadable = The SSH config cannot be read: { $reason }

## Host overview (FR-004, FR-008, FR-009, FR-037).
overview-search = Search hosts
overview-search-placeholder = Search by alias, host name, user or tag
overview-view-cards = Cards
overview-view-list = List
overview-sort = Sort
overview-sort-alias = By alias
overview-sort-hostname = By host name
overview-sort-health = By health
overview-columns = Columns
overview-large-config = Large config — Rooty may be slow
overview-count = { $shown ->
    [one] 1 host
   *[other] { $shown } hosts
}
overview-count-filtered = { $shown } of { $total } hosts
empty-no-config-title = No SSH config found
empty-no-config = Rooty looked for { $path }. Add hosts to that file, or choose another file in Settings.
empty-no-hosts-title = No hosts yet
empty-no-hosts = { $path } has no Host entries with a concrete name. Add a “Host name” block to see it here.
empty-no-matches = No hosts match “{ $query }”.
empty-choose-file = Choose config file…

## Hosts (FR-004, FR-016c).
host-target = { $user }@{ $host }:{ $port }
host-via = via { $jump }
host-via-command = via ProxyCommand
host-also = also { $aliases }
host-key-off = Host key checking off
host-key-accept-new = New keys accepted automatically
host-match-note = Some settings depend on Match conditions
host-tags = Tags: { $tags }

## List view columns (FR-008a).
column-status = Status
column-alias = Alias
column-hostname = Host name
column-user = User
column-port = Port
column-tags = Tags
column-cpu = CPU
column-memory = Memory
column-disk = Disk
column-load = Load
column-uptime = Uptime
column-updated = Updated
hosts-table = Hosts
layouts = Layouts
layout-save-as = Save layout as…
layout-save-as-title = Save column layout
layout-name = Layout name
layout-save = Save
layout-delete = Delete layout “{ $name }”
layout-alias-required = The alias column cannot be hidden.
layout-bad-name = Layout names are 1 to 40 characters.
layout-name-taken = A layout with that name exists.
layout-default-fixed = The Default layout cannot be deleted or renamed.
layout-not-found = That layout no longer exists.

dialog-cancel = Cancel

## Host details (FR-004, FR-016c).
details-title = { $host }
details-defined-in = Defined in { $source }
details-copy-settings = Copy settings from…
details-copy-settings-note = Hosts removed from the SSH config in the last 30 days. Copies metrics, appearance, clipboard and paste choices. Saved passwords and connection history are not copied.
details-hostname = Host name
details-user = User
details-port = Port
details-aliases = Aliases
details-proxy-jump = Jump hosts
details-proxy-command = Uses ProxyCommand
details-identity-files = Identity files
details-strict-host-key-checking = StrictHostKeyChecking
details-user-known-hosts-file = UserKnownHostsFile
details-known-hosts-command = KnownHostsCommand
details-server-alive-interval = ServerAliveInterval
details-tags = Tags
details-close = Close
host-key-off-explain = This host's SSH config turns host key checking off. Rooty, like ssh, will connect without verifying the server's identity, so a server pretending to be this host would not be noticed.
host-key-accept-new-explain = This host's SSH config accepts keys of servers seen for the first time without asking. A changed key is still refused.
ssh-g-run = Show what ssh will use (ssh -G)
ssh-g-running = Running ssh -G…
ssh-g-title = Settings from ssh -G
ssh-g-not-started = Could not run ssh: { $reason }
ssh-g-timed-out = ssh -G did not finish within { $seconds } seconds and was stopped.
ssh-g-failed = ssh -G failed: { $message }
ssh-g-failed-code = ssh -G failed with exit code { $code }.

## Quick host switcher (FR-010a).
switcher-dialog = Go to host
switcher-placeholder = Type part of a host name
switcher-no-results = No matching hosts

## Welcome panel (FR-031, FR-032, FR-033a).
welcome-title = Welcome to Rooty
welcome-config-found = Showing the hosts from { $path }.
welcome-config-missing = No SSH config was found at { $path }. Create it, or choose another file from the overview.
welcome-crash-reports = Send anonymous crash reports
welcome-crash-reports-detail = Only the app version, the operating system and the crash's stack trace are sent, with host names, user names and paths removed. You can change this in Settings.
welcome-link-handler = Open rooty:// links with Rooty
welcome-tips = Tips
welcome-tip-switcher = Press { $switcher } to jump to any host by typing part of its name.
welcome-tip-focus = Press { $focus } to move between the host list, tabs and terminal.
welcome-tip-tray = Rooty can keep running in the tray when you close its window: see Settings, Window.
welcome-close = Get started

## Terminal tabs (FR-017a, FR-017b, FR-017h, FR-017j).
tabs-hosts = Hosts
tab-close = Close tab
tab-reconnect = Reconnect
tab-connecting = connecting
tab-disconnected = disconnected
tab-host-not-in-config = host no longer in config
tab-host-not-in-config-explain = This host is no longer in your SSH config, so it cannot be reconnected. The session that is open keeps running.
tab-reconnect-running = The session is still running.
tab-reconnect-hint = Press Enter or choose Reconnect to connect again.
tab-label = { $host }, { $state }
tab-state-connected = connected
tab-close-confirm-title = Close the session to { $host }?
tab-close-confirm-body = The connection will be closed. Programs running in it will be stopped unless they were started to keep running.
tab-close-confirm-ok = Close session
quit-confirm-title = Quit Rooty?
quit-confirm-body = { $count ->
    [one] One session is open. It will be closed.
   *[other] { $count } sessions are open. They will be closed.
}
quit-confirm-ok = Quit

## How a session ended (FR-016, FR-017i).
end-running = running
end-user-closed = closed
end-remote-disconnect = closed by the server
end-network-lost = connection lost
end-ended-unexpectedly = ended unexpectedly
failure-unreachable = could not reach the host
failure-auth-rejected = login was rejected
failure-host-key-changed = the host's key has changed
failure-host-key-rejected = the host's key was not accepted
failure-ssh-missing = ssh could not be started
failure-other = the connection failed
failure-hop-connect = Could not connect to { $host } port { $port }: { $reason }
failure-hop-resolve = The name { $host } could not be found.
failure-hop-forward = The jump host was reached but could not reach the next host: { $reason }
host-key-not-trusted = The server's key is not in your known hosts and was not accepted.
host-key-changed = The server's key has changed
host-key-changed-explain = The key { $host } presented is different from the one in { $file } (line { $line }). This can mean someone is intercepting the connection, or the server was reinstalled. Only remove the old key if you know why it changed.
host-key-changed-fingerprint = New key: { $fingerprint }
host-key-changed-command = If you know why the key changed, remove the old key with this command, then check again:
host-key-copy-command = Copy command
host-key-check-again = Check again

## ssh discovery (FR-015a).
ssh-missing = OpenSSH was not found. Install the OpenSSH client, or choose the ssh program in Settings.
ssh-too-old = This OpenSSH is too old ({ $version }). Rooty needs OpenSSH 8.4 or newer.
ssh-unrecognized = The ssh program did not report an OpenSSH version. Choose an OpenSSH client in Settings.

## Remote sequences and paste (FR-017e).
clipboard-ask-title = { $host } wants to copy text to your clipboard
clipboard-ask-body = The program running on { $host } asked to put this text on your clipboard:
clipboard-allow-once = Allow once
clipboard-deny = Deny
clipboard-always = Always allow for this host
paste-warn-title = Paste several lines into { $host }?
paste-warn-body = This text has line breaks or control characters. Each line may run as a command as soon as it is pasted.
paste-warn-paste = Paste
paste-warn-dont-ask = Paste, and don't ask again for this host
hyperlink-open-title = Open this link?
hyperlink-open-body = The terminal link points to: { $url }
hyperlink-open-ok = Open link

## Secrets (FR-017, FR-017f).
secret-prompt-password = Password for { $host }
secret-prompt-passphrase = Passphrase for the key { $key } (connecting to { $host })
secret-prompt-ok = Connect
save-secret-title = Save in the system keychain?
save-secret-body = Rooty can keep this { $kind } for { $host } in your system's credential store and use it next time.
save-secret-kind-password = password
save-secret-kind-passphrase = passphrase
save-secret-yes = Save
save-secret-no = Don't save

## Appearance profiles and themes (FR-017g).
profile-error-name = A profile name must have 1 to 40 characters, without spaces at the ends.
profile-error-taken = Another profile already has this name.
profile-error-unknown = This profile no longer exists.
profile-error-default = The Default profile cannot be renamed or deleted.
profile-error-font-size = The font size must be between 6 and 72.
theme-error-extension = Rooty can import iTerm2 (.itermcolors), Windows Terminal (.json), Base16 (.yaml) and Alacritty (.toml) themes.
theme-error-too-large = The file is larger than 1 MB.
theme-error-parse = The file could not be read: { $reason }
theme-error-missing = The color { $color } is missing.
theme-error-bad-color = The color { $color } is not a valid color.

## Connection history (FR-017i).
history-title = Connection history
history-empty = No connections recorded for this host.
history-col-started = Started
history-col-duration = Duration
history-col-ended = How it ended
history-duration = { $hours ->
    [0] { $minutes ->
        [0] less than a minute
       *[other] { $minutes } min
    }
   *[other] { $hours } h { $minutes } min
}
history-clear-host = Clear this host's history
details-saved-secrets = Saved in the system keychain: { $what }
details-no-saved-secrets = Nothing saved in the system keychain for this host.

## Saved credentials page (FR-017f).
settings-title = Settings
settings-page-terminal = Terminal
settings-page-credentials = Saved credentials
credentials-intro = Passwords and key passphrases Rooty keeps in your system keychain. The secrets themselves are never shown.
credentials-empty = No passwords or passphrases are saved.
credentials-col-host = Host
credentials-col-what = Saved
credentials-remove = Remove
credentials-remove-all = Remove all
credentials-orphaned = host no longer in config
credentials-unavailable = The system keychain cannot be used ({ $reason }), so Rooty does not offer to save passwords. Connecting still works: type the password when asked.
credentials-locked = The system keychain is locked, so Rooty does not offer to save passwords. Unlock it in your system settings; connecting still works by typing the password.
credentials-remove-failed = Could not remove it from the system keychain: { $reason }

## Terminal settings page (FR-010d, FR-017e, FR-017g).
terminal-settings-profile = Profile
terminal-settings-font = Font
terminal-settings-font-size = Font size
terminal-settings-font-default = Default monospace font
terminal-settings-cursor = Cursor
terminal-settings-cursor-blink = Blinking cursor
terminal-settings-theme = Color theme
terminal-settings-import = Import theme…
terminal-settings-import-done = { $count ->
    [one] Imported one theme.
   *[other] Imported { $count } themes.
}
terminal-settings-scrollback = Scrollback lines
terminal-settings-announce = Read new terminal output aloud with a screen reader
terminal-settings-new-profile = New profile
terminal-settings-profile-name = Profile name
terminal-settings-create = Create
terminal-settings-delete-profile = Delete profile
terminal-settings-hosts = Per-host choices
terminal-settings-hosts-empty = No host has its own clipboard, paste or profile choice.
terminal-settings-clipboard = Clipboard writes
terminal-settings-paste = Paste warning
scrollback-estimate = about { $mb } MB per tab
cursor-block = Block
cursor-bar = Bar
cursor-underline = Underline
clipboard-choice-ask = Ask
clipboard-choice-allow = Allow
clipboard-choice-deny = Deny
paste-choice-warn = Warn
paste-choice-off = Don't warn
profile-deleted-hosts = { $count ->
    [one] The host { $hosts } now uses the Default profile.
   *[other] These hosts now use the Default profile: { $hosts }.
}

## Restoring tabs (FR-017d).
restore-title = Reopen the tabs from last time?
restore-body = { $count ->
    [one] Connect to { $hosts } again.
   *[other] Connect to these { $count } hosts again: { $hosts }.
}
restore-skipped = Not reopened because they are no longer in your SSH config: { $hosts }.
restore-yes = Reopen
restore-no = Not now
restore-never = Don't ask again

## Hosts requested at launch (FR-033, FR-033a).
notice-unknown-hosts = { $count ->
    [one] { $hosts } is not a host in your SSH config, so it was not opened.
   *[other] These are not hosts in your SSH config, so they were not opened: { $hosts }.
}
link-rejected-not-rooty = it is not a rooty:// link
link-rejected-form = only rooty://open/<host> is accepted, with nothing else in the link
link-rejected-several = only one link can be opened at a time
launch-confirm-title = Connect to { $alias }?
launch-confirm-body = A link asks Rooty to connect to { $alias } ({ $hostname }). Connect only if you opened this link yourself.
launch-confirm-ok = Connect

## Screen reader in terminals (FR-010d).
terminal-output-lines = { $count ->
    [one] { $count } line of output
   *[other] { $count } lines of output
}
terminal-review-start = Review mode. { $text }, line { $line } of { $total }. Arrows move, Escape ends review.
terminal-review-line = { $text }, line { $line } of { $total }
terminal-review-blank = blank
terminal-review-edge = No more lines
terminal-review-end = Review mode off

## Grouping and tags (FR-011–FR-014)
dialog-ok = OK
overview-group = Group
overview-group-none = No grouping
overview-group-tags = By tag
overview-group-domain = By domain
group-untagged = Untagged
group-ip-addresses = IP addresses
group-no-domain = No domain
group-header-expanded = { $name }, group, { $count ->
    [one] 1 host
   *[other] { $count } hosts
  }, expanded
group-header-collapsed = { $name }, group, { $count ->
    [one] 1 host
   *[other] { $count } hosts
  }, collapsed
host-menu-connect = Connect
host-menu-details = Details
host-menu-edit-tags = Edit tags…
tag-menu-rename = Rename tag…
tag-menu-delete = Delete tag…
tag-editor-title = Tags for { $host }
tag-editor-placeholder = Add tags, separated by commas
tag-editor-add = Add
tag-editor-save = Save
tag-editor-current = Current tags
tag-editor-none = No tags yet.
tag-editor-remove = Remove tag { $tag }
tag-editor-suggestions = Used on other hosts:
tag-editor-mixed-block = This host's Host line also has wildcard patterns. Tags will apply only to { $names }; hosts matched by the wildcards are not affected.
tag-error-empty = Enter a tag name.
tag-error-too-long = Tags can be at most 64 characters long.
tag-error-bad-char = Tags cannot contain commas or line breaks.
tag-error-duplicate = This host already has that tag.
tag-not-saved-title = Tag change not saved
tag-not-saved = The tag change was not saved: { $reason } The hosts were read again from the config.
tag-reason-changed = the file was changed by another program since Rooty read it.
tag-reason-read-only = the file is read-only.
tag-reason-not-editable = this host's block cannot be edited.
tag-rename-title = Rename tag “{ $tag }”
tag-rename-hint = The tag is renamed on every host, in every config file.
tag-rename-ok = Rename
tag-delete-title = Delete tag “{ $tag }”?
tag-delete-body = “{ $tag }” is removed from { $count ->
    [one] 1 host
   *[other] { $count } hosts
  }, in every config file. The hosts stay in your config.
tag-delete-ok = Delete tag
tag-op-blocked-title = Tag not changed
tag-op-blocked = Nothing was changed, because these files cannot be written right now:
tag-op-failed-title = Tag change failed
tag-op-failed = Writing { $file } failed: { $reason }
tag-op-restored = { $count ->
    [one] 1 file already changed was put back as it was.
   *[other] { $count } files already changed were put back as they were.
  }
tag-op-review = These files were changed by another program after Rooty wrote them, so they were left as they are. Each one's copy from before the change is shown next to it:

# Metrics (FR-019, FR-022, FR-024a, FR-025, FR-010b)
metric-cpu = CPU
metric-memory = Memory
metric-disk = Disk
metric-load = Load
metric-uptime = Uptime
metrics-percent = { $n }%
metrics-state-disabled = Metrics off
metrics-state-pending = Waiting for first update
metrics-state-ok = OK
metrics-state-stale = Stale
metrics-state-unreachable = Unreachable
metrics-state-auth-required = Authentication required
metrics-state-host-key-untrusted = Host key not trusted
metrics-state-host-key-changed = Host key changed
metrics-state-unavailable = Metrics unavailable
metrics-label-reduced-on-battery = Reduced on battery
metrics-label-paused-low-power = Paused: low-power mode
metrics-label-paused-by-user = Paused
metrics-ago-seconds = { $n } s
metrics-ago-minutes = { $n } min
metrics-ago-hours = { $n } h
metrics-ago-days = { $n } d
metrics-updated = Updated { $ago } ago
metrics-over-threshold = Over threshold: { $metrics }
metrics-load = Load { $value }
metrics-uptime = Up { $value }
metrics-uptime-days = { $d } d { $h } h
metrics-uptime-hours = { $h } h { $m } min
metrics-uptime-minutes = { $m } min
metrics-uptime-seconds = { $s } s
details-metrics-state = Metrics status
details-metrics-mode = Collection
details-metrics-cpu = CPU usage
details-metrics-memory = Memory usage
details-metrics-disk = Root filesystem usage
details-metrics-load = Load average (1 min)
details-metrics-uptime = Uptime
details-metrics-over = Over threshold
details-metrics-collected = Last update
details-metrics-attempted = Last attempt
details-metrics-error = Last error
metrics-summary-none = Metrics are off for all hosts.
metrics-summary = Metrics for { $total } hosts: { $parts }.
metrics-summary-attention = Needs attention ({ $count }): { $hosts }.
metrics-summary-host-key-changed = { $count } with a changed host key
metrics-summary-unreachable = { $count } unreachable
metrics-summary-over-threshold = { $count } over a threshold
metrics-summary-needs-attention = { $count } needing authentication or a trusted host key
metrics-summary-stale = { $count } stale
metrics-summary-ok = { $count } OK
metrics-summary-unavailable = { $count } unavailable
metrics-summary-off = { $count } waiting for the first update
metrics-error-cap = Metrics can be on for at most { $limit } hosts, and { $enabled } are on now. This would make it { $would_be }, so nothing was changed.
metrics-error-interval = The refresh interval must be at least { $min } seconds.
metrics-error-threshold = A threshold must be between { $min } and { $max } percent.
metrics-error-group-threshold = Thresholds can be set for all hosts or for a single host, not for a group.
metrics-error-probes = The number of probes at once must be between { $min } and { $max }.
overview-metrics = Metrics
metrics-menu-all-hosts = Metrics for all hosts
metrics-menu-pause = Pause metrics
metrics-menu-power-saving = Save power (slower on battery, paused in low-power mode)
metrics-menu-interval = Refresh every { $interval }
metrics-menu-summary = Announce status summary
metrics-host-on = Metrics on for this host
metrics-host-off = Metrics off for this host
metrics-host-inherit = Metrics follow the group or default
metrics-group-on = Metrics on for this group
metrics-group-off = Metrics off for this group
metrics-group-inherit = Metrics follow the default
metrics-check-again = Check host key again
metrics-status-area = Metrics status
details-metrics-title = Metrics
details-metrics-thresholds = Alert thresholds
metrics-threshold-line = { $metric }: { $value }%
metrics-threshold-default = (default)
metrics-threshold-lower = Lower { $metric } threshold
metrics-threshold-raise = Raise { $metric } threshold
metrics-threshold-reset = Use the default { $metric } threshold
metrics-threshold-up = +5
metrics-threshold-down = −5
metrics-threshold-reset-short = Reset
metrics-error-title = Metrics setting not changed
metrics-no-ssh = ssh was not found
settings-page-keymap = Keyboard shortcuts
keymap-preset = Shortcut set
keymap-preset-default = Rooty
keymap-preset-windows-terminal = Windows Terminal
keymap-preset-gnome-terminal = GNOME Terminal
keymap-preset-iterm2 = iTerm2
keymap-change = Change
keymap-reset = Reset
keymap-reset-all = Reset all shortcuts
keymap-remove = Remove
keymap-none = None
keymap-locked = This shortcut can be changed but not removed.
keymap-changed = Changed
keymap-import = Import…
keymap-export = Export…
keymap-type-shortcut = Type a shortcut, for example { $example }
keymap-enter-for = Shortcut for { $action }
keymap-applied = Shortcut set to { $shortcut }.
keymap-exported = Shortcuts saved to { $path }.
keymap-imported = Shortcuts imported.
keymap-imported-skipped = Shortcuts imported. { $count } entries were left out:
keymap-import-failed = The file could not be read: { $reason }
keymap-warning-duplicate = Also used by: { $actions }.
keymap-import-skipped = { $action }: { $reason }
keymap-error-syntax = “{ $item }” is not a shortcut. Use modifiers and a key, for example Ctrl+Shift+K.
keymap-error-unknown-action = There is no action “{ $item }”.
keymap-error-plain-ctrl = “{ $item }” would take a key that terminal programs use. Add Shift, for example Ctrl+Shift+K.
keymap-error-cmd = Cmd is a macOS key; “{ $item }” cannot be used here.
keymap-error-reserved = “{ $item }” is reserved by macOS and cannot be used.
keymap-error-must-stay-bound = “{ $item }” must always have a shortcut.
settings-page-data = Privacy and data
data-crash-heading = Crash reports
data-reset-heading = Reset
data-reset-intro = Reset Rooty removes all of Rooty's own data for your user and starts it again as if for the first time. Your SSH files are never changed.
data-reset-button = Reset Rooty…
reset-title = Reset Rooty?
reset-intro = This deletes, for your user:
reset-item-settings = settings
reset-item-keymap = keyboard shortcuts
reset-item-themes = imported themes
reset-item-history = connection history
reset-item-tabs = saved tab layout
reset-item-updater = update state
reset-item-logs = logs
reset-item-crash-reports = crash reports not yet sent
reset-ssh-untouched = Nothing in your .ssh folder is changed, including tags, known hosts and Rooty's backups. These folders will be deleted:
reset-credentials = Also delete saved passwords and passphrases from the system keychain
reset-confirm = Reset and restart

## Tray icon (FR-017c)
tray-health-ok = Rooty: all hosts are fine
tray-health-warn = Rooty: some hosts are over a threshold
tray-health-down = Rooty: some hosts are unreachable
tray-open = Open Rooty
tray-quit = Quit Rooty
tray-unsupported = This desktop has no system tray, so closing the window always quits Rooty.

## General settings (FR-007a, FR-010e, FR-017c, FR-028b, FR-029, FR-033a)
settings-page-general = General
settings-on = On
settings-off = Off
settings-appearance = Appearance
settings-appearance-system = Follow the system
settings-appearance-light = Light
settings-appearance-dark = Dark
settings-close = When the window is closed
settings-close-quit = Quit Rooty
settings-close-tray = Keep running in the tray
settings-restore = Open tabs at start
settings-restore-ask = Offer to reopen them
settings-restore-never = Start empty
settings-updates = Automatic updates
settings-updates-managed = Managed by your administrator.
settings-updates-package = Updates come from your system's package manager.
settings-updates-flathub = Updates come from Flathub.
settings-log = Log detail
settings-log-info = Normal
settings-log-debug = Debug
settings-links = Open rooty:// links with Rooty
