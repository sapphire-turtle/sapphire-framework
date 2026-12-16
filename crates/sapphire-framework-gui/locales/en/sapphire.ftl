# sapphire-framework-gui's own strings. Keys are `sapphire-<area>-<what>`.

sapphire-settings = Settings

# The workspace's state badge (`views::model::Badge`). `$star` is `yes` or `no`; `$pending`
# is the files still to embed, 0 for none.
sapphire-badge-syncing = syncing · { $peers } { $peers ->
        [one] peer
       *[other] peers
    }{ $star ->
        [yes] { " · star" }
       *[no] { "" }
    }{ $pending ->
        [0] { "" }
       *[other] { " · embedding " }{ $pending }{ " pending" }
    }
sapphire-badge-paused = paused: { $reason }
sapphire-badge-error = error: { $reason }
sapphire-badge-not-synced = not synced
sapphire-badge-unreachable = unreachable

# Why a folder was refused for "Move…" and "New…".
sapphire-move-unmovable = { $path } cannot be moved
sapphire-move-exists = { $folder } already has a { $name }
sapphire-new-unreadable = { $path }: { $error }
sapphire-new-not-empty = Choose an empty folder ({ $path } is not empty)

# A device's roles, in its row.
sapphire-role-primary = primary
sapphire-role-secondary = secondary

sapphire-embedding-off = Embedding is off
sapphire-embedding-off-note = Embedding is off: { $note }

# The file browser's errors. `$error` is the system's own text.
sapphire-files-symlink = { $path } is a symbolic link
sapphire-files-outside = { $path } is not a path inside the workspace
sapphire-files-io-error = { $error }

# An error from the app server, shown as it came.
sapphire-error-text = { $text }

# Buttons used on several screens.
sapphire-action-add = Add
sapphire-action-cancel = Cancel
sapphire-action-clear = Clear
sapphire-action-copy = Copy
sapphire-action-create = Create
sapphire-action-remove = Remove
sapphire-action-rename = Rename
sapphire-action-retire = Retire
sapphire-action-save = Save
sapphire-action-set = Set

# "Type <name> to confirm:". `$name` is shown in bold, and so is the name in "join as".
sapphire-confirm-type = Type { $name } to confirm:

# Why a screen has nothing to show.
sapphire-unavailable-server = The { $app } server is not available.
sapphire-unavailable-hint = See Settings → About.

# The Settings list and the About page.
sapphire-settings-general = General
sapphire-settings-appearance = Appearance
sapphire-settings-sync = Sync
sapphire-settings-workspace = Workspace
sapphire-settings-devices = Devices
sapphire-settings-api-keys = API keys
sapphire-settings-embedding = Embedding
sapphire-settings-about = About
sapphire-settings-version = Version { $version }
sapphire-settings-services = Services

# The health dot's hover text.
sapphire-shell-connecting = Connecting…
sapphire-shell-healthy = Services running
sapphire-shell-update = An update is available
sapphire-shell-problem = A service needs attention

# Whether this device's edits have reached another device, on the status bar.
sapphire-sync-syncing = Syncing…
sapphire-sync-syncing-tooltip = Sending your latest edits to a connected device. Keep the app open until it says synced.
sapphire-sync-stuck = Not sent — no peer connected
sapphire-sync-stuck-tooltip = Your latest edits are only on this device. They are sent when another device of the workspace is online.
sapphire-sync-synced = Synced
sapphire-sync-synced-tooltip = Nothing waits to be sent.
sapphire-sync-synced-to = Synced to { $peer } · { $time }
sapphire-sync-delivered-tooltip = Every edit made here has reached another device: it is safe to close.

# The services' status line.
sapphire-banner-connecting = Connecting…
sapphire-banner-not-running = not running
sapphire-banner-incompatible = incompatible: { $message }
sapphire-banner-error = error: { $message }
sapphire-banner-running = running { $version }
sapphire-banner-install = Install & start service
sapphire-banner-update = { $app } { $version } is available. Install it, then restart the service.
sapphire-banner-release-notes = Release notes
sapphire-banner-by-hand = To install by hand:

# The Workspace screen.
sapphire-workspaces-title = Workspace
sapphire-workspaces-none = No workspace yet. Open an existing folder, create a new one, or join one with a ticket.
sapphire-workspaces-create-default = Create a workspace
sapphire-workspaces-create-default-hint = In { $path }
sapphire-workspaces-remove = Remove…
sapphire-workspaces-move = Move…
sapphire-workspaces-move-title = Choose where to move { $name } (it keeps its folder name)
sapphire-workspaces-show-folder = Open folder
sapphire-workspaces-stop-sync = Stop sync
sapphire-workspaces-start-sync = Start sync
sapphire-workspaces-switch = Switch to another workspace
sapphire-workspaces-switch-hint = Only the selected workspace syncs on this device.
sapphire-workspaces-open-folder = Open folder…
sapphire-workspaces-open-title = Open a workspace folder
sapphire-workspaces-new = New…
sapphire-workspaces-new-title = Choose an empty folder for the new workspace
sapphire-workspaces-new-name = New workspace name
sapphire-workspaces-exists = { $name } already exists
sapphire-workspaces-remove-title = Remove workspace
sapphire-workspaces-remove-body = { $name } stops syncing on this device. Other devices keep their copies and go on syncing it.
sapphire-workspaces-delete-too = Also delete the folder and every file in it
sapphire-workspaces-remove-delete = Remove and delete

# The Devices screen.
sapphire-devices-title = Devices
sapphire-devices-invite = Invite…
sapphire-devices-invite-title = Invite a device
sapphire-devices-ticket = Give this ticket to the new device. It works once.
sapphire-devices-join-as = On the new device, join as «{ $name }»
sapphire-devices-new-name = The new device's name
sapphire-devices-valid-for = Valid for
sapphire-devices-create-ticket = Create ticket
sapphire-devices-availability = availability { $tier }/3
sapphire-devices-availability-hover = How much of the last week this device's app server was running: 3 is 99 % or more, 2 is 95 %, 1 is 80 %, 0 is less. A device with under a week of history is one lower.
sapphire-devices-this = (this device)
sapphire-devices-priority = priority
sapphire-devices-retire-title = Retire device
sapphire-devices-retire-body = A retired device can no longer connect. Its record stays.

# How long an invite lasts.
sapphire-ttl-hour = 1 hour
sapphire-ttl-day = 24 hours
sapphire-ttl-week = 7 days

# The API keys screen: corundum's keys page over the served workspace's keys.
sapphire-api-keys-no-workspace = Choose a workspace to manage its API keys.

# The Embedding screen.
sapphire-embedding-title = Embedding

# The file browser.
sapphire-files-title = Files
sapphire-history-title = History
sapphire-files-no-workspace = No workspace yet — choose one in Settings → Workspace.
sapphire-files-back = ← Files
sapphire-files-select = Select a file to preview it.
sapphire-files-refresh = Refresh
sapphire-files-empty = This folder is empty.
sapphire-files-symlink-hover = A symbolic link: not followed.
sapphire-files-binary = Binary file, { $size } — no preview.
sapphire-files-truncated = Showing the first { $size }.

# The deprecated workspace list.
sapphire-manager-title = Workspaces
sapphire-manager-open-existing = Open Existing…
sapphire-manager-new = New
sapphire-manager-none = No workspaces yet.
sapphire-manager-none-hint = Create a new one or open an existing folder.
sapphire-manager-unreachable = unreachable
sapphire-manager-invalid = (invalid: no path)
sapphire-manager-delete = Delete
sapphire-manager-open = Open
sapphire-manager-new-title = New Workspace
sapphire-manager-name = Name
sapphire-manager-name-hint = e.g. My Timer
sapphire-manager-remove-title = Remove Workspace
sapphire-manager-remove-body = This removes the workspace from the list.
sapphire-manager-remove-hint = Files on disk are not deleted.
sapphire-manager-pick-title = Open workspace folder
sapphire-manager-not-workspace = '{ $path }' is not a { $app } workspace

# Words several settings pages share: the scopes (tabs), where a value comes from, and the
# separator of a list of names.
sapphire-scope-device = Device
sapphire-scope-workspace = Workspace
sapphire-origin-device = from device
sapphire-origin-workgroup = from workgroup
sapphire-origin-workspace = from workspace
sapphire-origin-default = default
sapphire-list-separator = { ", " }

# The Appearance page. `$names` is a list of the sections' names, `$origin` where the values
# come from.
sapphire-appearance-name-theme = light/dark
sapphire-appearance-name-contrast = contrast
sapphire-appearance-name-accent = accent
sapphire-appearance-name-language = language
sapphire-appearance-inherited = { $names }: { $origin }
sapphire-appearance-own = This device uses its own { $names }

# The settings pages made from the schema. The sections' and keys' own names come from the
# schema and are not translated.
sapphire-settings-configuration = Configuration
sapphire-settings-load = Load settings
sapphire-config-reload = Reload
sapphire-config-no-workspace = No workspace is selected
sapphire-config-restart = restart
sapphire-config-restart-hover = Takes effect after a restart
sapphire-config-changed-elsewhere = changed elsewhere
sapphire-config-removed-here = removed here on Apply ↺
sapphire-config-keep = Keep it
sapphire-config-remove-from = Remove from { $tab }
sapphire-config-revert = Revert
sapphire-config-apply = Apply
sapphire-config-empty = must not be empty
sapphire-config-not-set-range = not set ({ $min }..={ $max })
sapphire-config-one-per-line = one per line
sapphire-config-secret-set = set
sapphire-config-secret-not-set = not set

# The restart banner. `$keys` is the settings' keys.
sapphire-restart-app-line = the { $app } server needs a restart to apply: { $keys }
sapphire-restart-app-button = Restart { $app } server

sapphire-app-service-question = Keep { $app } running in the background?
sapphire-app-service-reason = Its MCP server, its HTTP clients and sync need it while the window is closed.

# Step 4 of the bridge removal (#442): the app server's own pages.
sapphire-settings-network = Network
sapphire-action-restore = Restore
sapphire-devices-no-workspace = No workspace is open. See the Workspace screen.
sapphire-devices-not-synced = This workspace does not sync yet. Start syncing it on the Workspace screen to invite a device.
sapphire-devices-retired = (retired)
# The embedding screen's status line. `$loaded` is `yes` or `no`; `$note` is the server's own
# text.
sapphire-embedding-with = Embedding with { $model } ({ $dimension } dimensions), { $loaded ->
        [yes] loaded
       *[no] not loaded
    }
sapphire-embedding-with-note = Embedding with { $model } ({ $dimension } dimensions), { $loaded ->
        [yes] loaded
       *[no] not loaded
    } — { $note }
sapphire-embedding-unknown = This server does not say what it embeds with; update it.
sapphire-embedding-scopes = The models are the workspace's, the same on every device; the switches, the cache and the API key are this device's.
sapphire-join-ticket = Ticket
sapphire-join-paste = Paste
sapphire-join-invited-name = The name this device was invited as
sapphire-join-claim = This device was a member before: keep its old record
sapphire-join-folder = Folder name
sapphire-join-folder-title = Choose an empty folder for the workspace
sapphire-join-button = Join
sapphire-workspaces-join = Join a workspace
sapphire-workspaces-join-hint = With a ticket from Settings › Devices › Invite on one of its devices.
sapphire-appearance-use-workspace = Use the workspace's

# The indicator beside an app's Save button (#433): whether that save has left.
sapphire-save-syncing = Saving…
sapphire-save-syncing-tooltip = Sending this save to a connected device. Keep the app open until it says saved.
sapphire-save-stuck = Not sent — no peer connected
sapphire-save-stuck-tooltip = This save is only on this device. It is sent when another device of the workspace is online.
sapphire-save-synced = Saved
sapphire-save-synced-tooltip = Nothing waits to be sent.
sapphire-save-synced-to = Saved to { $peer } · { $time }
sapphire-save-delivered-tooltip = This save has reached another device: it is safe to close.
