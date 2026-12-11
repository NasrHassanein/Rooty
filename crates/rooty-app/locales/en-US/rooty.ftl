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
