# pmflow Keymap

V1 has **no remapping**. Bindings are hard-coded in `crates/tui/src/keymap.rs`.
Future user-defined bindings will live under `config.keymap`
(see `crates/cli/src/config.rs`).

`Ctrl-C` always quits, regardless of view (including while typing in chat).
View-specific keys (e.g. `j`/`k`) never fire while typing in Chat.

## Global (active in Dashboard, Alerts, Help)

| Key                | Action                            |
| ------------------ | --------------------------------- |
| `q`                | Quit                              |
| `Ctrl-C`           | Quit (everywhere, incl. chat)     |
| `?`                | Help overlay                      |
| `Tab`              | Next project                      |
| `Shift-Tab`        | Prev project                      |
| `1`                | Switch to Dashboard               |
| `2`                | Switch to Chat                    |
| `3`                | Switch to Alerts                  |
| `4`                | Switch to Help                    |
| `r`                | Manual refresh current project    |
| `R` / `Shift-R`    | Manual refresh all projects       |

## Dashboard

| Key            | Action                               |
| -------------- | ------------------------------------ |
| `j` / `Down`   | Scroll down within focused zone      |
| `k` / `Up`     | Scroll up                            |
| `h` / `Left`   | Focus previous zone                  |
| `l` / `Right`  | Focus next zone                      |
| `Enter`        | Drill into focused widget            |

## Chat

Global bindings are **suppressed** while in Chat — letters and digits flow
into the input buffer instead. `Ctrl-C` still quits.

| Key             | Action                                    |
| --------------- | ----------------------------------------- |
| any printable   | Append to input buffer (`ChatInput(c)`)   |
| `Enter`         | Submit                                    |
| `Shift-Enter`   | Newline in multiline input                |
| `Ctrl-R`        | Reverse-history-search overlay            |
| `Up`            | Cycle history older                       |
| `Down`          | Cycle history newer                       |
| `/` (at start)  | Slash-command mode (T20)                  |
| `Esc`           | Cancel reverse-search / clear input       |

### Reverse-search overlay

Renders as `(reverse-i-search) `query`: matched_message`.
Implemented by `keymap::ReverseSearch`:

- Type characters → narrow matches (case-insensitive substring).
- `Ctrl-R` / `Up` → step to older match.
- `Down` → step to newer match.
- `Enter` → accept current match into input buffer.
- `Esc` → cancel.

## Alerts

| Key            | Action                                     |
| -------------- | ------------------------------------------ |
| `j` / `Down`   | Move down list                             |
| `k` / `Up`     | Move up list                               |
| `s`            | Snooze prompt (modal asks duration)        |
| `a`            | Acknowledge                                |
| `Enter`        | Open ticket in browser (`open`/`xdg-open`) |

## Help

Only global bindings are active. View-specific keys (`j`, `k`, etc.) are
ignored.

## Future: Remapping

Not supported in V1. The planned location is `config.keymap` in the user's
`~/.config/pmflow/config.toml`. Schema TBD.
