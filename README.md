# os-notification-watcher

Watches the operating system's notifications and runs configurable commands
whenever a notification matches a watcher's regex filters. Each watcher pairs
its own filters with its own action, and any number of watchers can be
configured. Actions are fully agnostic — any executable, shell line, or script
path, not tied to any specific tool.

## How it works

1. A platform listener captures notifications from the OS.
   - **Linux**: becomes a D-Bus session-bus monitor and intercepts every
     `org.freedesktop.Notifications.Notify` method call.
   - **Windows**: planned, backed by the WinRT `UserNotificationListener` API
     (behind the same `NotificationListener` trait; not implemented yet).
2. Each notification is matched against every watcher's filters.
3. Every watcher that matches runs its action, throttled by a per-watcher
   cooldown and a global maximum-concurrency limit.

## Configuration

The config file is TOML. It is resolved in this order:

1. First CLI argument: `os-notification-watcher /path/to/config.toml`
2. `OS_NOTIFICATION_WATCHER_CONFIG` environment variable
3. `./config.toml`

Take a look in the full example:

```toml
[[watchers]]
name = "slack-code-review"

[watchers.filters]
match_mode = "all"
app_name = "(?i)slack"
message = "(?i)review|pr"

[watchers.action]
command = "claude"
args = [
  "--dangerously-skip-permissions", 
  "-p", 
  "Answer this message: '$$BODY$$' following the rules from this file ~/RULES.md"
]
working_dir = "/home/user/git"

[[watchers]]
name = "start-debug"

[watchers.filters]
app_name = "(?i)slack"
message = "(?i)alerts|incident"

[watchers.action]
path = "/home/user/scripts/handle-teams.sh"
args = ["Take a look at $$SUMMARY$$ to check this $$BODY$$ alert, start a debug"]

[[watchers]]
name = "open-meeting"
action = "Open chrome and enter in my next meeting in google calendar!"

[watchers.filters]
app_name = "(?i)chrome"
message = "(?i)calendar|agenda"

[behavior]
cooldown_seconds = 30
max_concurrent = 1
pass_notification_env = true
```

### `[[watchers]]`

Each `[[watchers]]` entry is an independent pairing of filters and an action.
A single notification can match — and trigger — several watchers.

| Key       | Meaning                                                              |
| --------- | -------------------------------------------------------------------- |
| `name`    | Optional label used in logs. Defaults to `watcher-<position>`.       |
| `filters` | Optional filter table (see below). Empty filters match everything.   |
| `action`  | Required. A shell string or an action table (see below).             |

### `[watchers.filters]`

| Key          | Meaning                                                                 |
| ------------ | ----------------------------------------------------------------------- |
| `match_mode` | `"any"` (default) or `"all"` — how multiple filters are combined.       |
| `app_name`   | Optional regex matched against the notifying application's name.        |
| `message`    | Optional regex matched against `summary` + `body`.                      |

If a watcher sets no filter, **every** notification triggers its action. If
both are set, `match_mode` decides whether either or both must match.

### `[watchers.action]`

The action accepts three forms:

1. **Shell string** — `action = "echo hi >> /tmp/log"`. The line runs through
   the platform shell (`sh -c` on Unix, `cmd /C` on Windows), so pipes,
   redirection, and environment variables work.
2. **Script path** — an action table with `path`. The file at `path` is
   executed directly (it must be executable on Unix).
3. **Command** — an action table with `command`. The executable is resolved
   from `PATH` and spawned without a shell.

`command` and `path` are mutually exclusive; exactly one must be set in the
table form.

| Key           | Meaning                                                        |
| ------------- | -------------------------------------------------------------- |
| `command`     | Executable to run (resolved from `PATH`).                      |
| `path`        | Path to a script or binary to execute directly.                |
| `args`        | List of arguments.                                             |
| `working_dir` | Directory the command runs in.                                 |
| `env`         | Extra environment variables (`[watchers.action.env]` table).   |

#### Placeholders

The `command`, the shell string, each `args` entry, and every `env` value
support placeholders that are replaced with the incoming notification's fields
before the command runs:

| Placeholder   | Replaced with                |
| ------------- | ---------------------------- |
| `$$APP$$`     | application name             |
| `$$SUMMARY$$` | notification title (summary) |
| `$$BODY$$`    | notification body            |

In the `command`/`path` forms, placeholders are substituted as plain text into
a single argument (they are **not** run through a shell), so the message
cannot break argument boundaries. In the **shell string** form the whole line
goes through the shell, so a placeholder there can break quoting or inject
commands — prefer the injection-safe environment variables
(`NOTIFY_APP_NAME`, `NOTIFY_SUMMARY`, `NOTIFY_BODY`) enabled by
`pass_notification_env`, as the `quick-shell` example above does.

### `[behavior]`

Behavior is global. The cooldown is tracked per watcher, while
`max_concurrent` caps simultaneous executions across all watchers.

| Key                     | Default | Meaning                                                                    |
| ----------------------- | ------- | -------------------------------------------------------------------------- |
| `cooldown_seconds`      | `30`    | Minimum seconds between two executions of the same watcher.                |
| `max_concurrent`        | `1`     | Maximum simultaneous executions across all watchers.                       |
| `pass_notification_env` | `false` | If `true`, exposes `NOTIFY_APP_NAME`, `NOTIFY_SUMMARY`, `NOTIFY_BODY`.      |

## Running

```bash
cargo run --release -- config.toml
```

Adjust log verbosity with `RUST_LOG`, e.g. `RUST_LOG=debug cargo run`.

## Notes (Linux)

- The listener captures both the classic `org.freedesktop.Notifications.Notify`
  interface and the XDG Desktop Portal `org.freedesktop.portal.Notification.AddNotification`
  interface, so it works for regular apps and for sandboxed/Snap/Flatpak apps
  that route through the portal.
- The portal path does not expose the originating application name, so on
  confined environments prefer the `message` filter over `app_name`.
- A single notification can appear on the bus more than once (e.g. the portal
  call plus the daemon call it relays). The `cooldown_seconds` throttle
  naturally de-duplicates these back-to-back captures; keep it non-zero in
  production.
