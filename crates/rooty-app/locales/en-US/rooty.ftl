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
notice-metrics-slowed = Metrics are collected less often because { $count } hosts take too long to answer.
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
