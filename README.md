# os-notification-watcher

Watches the operating system's notifications and runs a configurable command
whenever a notification matches an optional regex filter. The command is fully
agnostic — it can be any executable, not tied to any specific tool.

## How it works

1. A platform listener captures notifications from the OS.
   - **Linux**: becomes a D-Bus session-bus monitor and intercepts every
     `org.freedesktop.Notifications.Notify` method call.
   - **Windows**: planned, backed by the WinRT `UserNotificationListener` API
     (behind the same `NotificationListener` trait; not implemented yet).
2. Each notification is matched against the regex filters in the config.
3. On a match, the configured command runs, throttled by a cooldown and a
   maximum-concurrency limit.

## Configuration

The config file is TOML. It is resolved in this order:

1. First CLI argument: `os-notification-watcher /path/to/config.toml`
2. `OS_NOTIFICATION_WATCHER_CONFIG` environment variable
3. `./config.toml`

Take a look in the full example:

```toml
[filters]
match_mode = "all"
app_name = "(?i)slack"
message = "(?i)execute|envie"

[action]
command = "claude"
args = ["--dangerously-skip-permissions", "-p", "Responda essa mensagem: $$MENSAGEM$$. Seguindo as regras desse arquivo ~/RULES.md"]
working_dir = "/home/user/git"

[behavior]
cooldown_seconds = 30
max_concurrent = 1
pass_notification_env = true
```

### `[filters]`

| Key          | Meaning                                                                 |
| ------------ | ----------------------------------------------------------------------- |
| `match_mode` | `"any"` (default) or `"all"` — how multiple filters are combined.       |
| `app_name`   | Optional regex matched against the notifying application's name.        |
| `message`    | Optional regex matched against `summary` + `body`.                      |

If no filter is set, **every** notification triggers the command. If both are
set, `match_mode` decides whether either or both must match.

### `[action]`

| Key           | Meaning                                                    |
| ------------- | ---------------------------------------------------------- |
| `command`     | Executable to run (required).                              |
| `args`        | List of arguments.                                         |
| `working_dir` | Directory the command runs in.                             |
| `env`         | Extra environment variables (`[action.env]` table).        |

#### Placeholders

The `command`, each `args` entry, and every `env` value support placeholders
that are replaced with the incoming notification's fields before the command
runs:

| Placeholder                          | Replaced with                     |
| ------------------------------------ | --------------------------------- |
| `$$APP$$`                            | application name                  |
| `$$TITULO$$` / `$$TITLE$$` / `$$SUMMARY$$` | notification title (summary) |
| `$$MENSAGEM$$` / `$$MESSAGE$$` / `$$BODY$$` | notification body            |

Placeholders are substituted as plain text into a single argument (they are
**not** run through a shell), so the message cannot break argument boundaries.
If you interpolate the value inside a `sh -c` / `bash -c` script string, quote
it or prefer the injection-safe environment variables
(`NOTIFY_APP_NAME`, `NOTIFY_SUMMARY`, `NOTIFY_BODY`) enabled by
`pass_notification_env`.

### `[behavior]`

| Key                     | Default | Meaning                                                                    |
| ----------------------- | ------- | -------------------------------------------------------------------------- |
| `cooldown_seconds`      | `30`    | Minimum seconds between two command executions.                            |
| `max_concurrent`        | `1`     | Maximum simultaneous command executions.                                   |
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
