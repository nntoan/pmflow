# pmflow CLI

## pmflow setup

The setup command initializes your configuration and guides you through setting up credentials for JIRA, Bitbucket, and LLM providers.

- **Full Wizard**: Running `pmflow setup` without subcommands launches the full interactive wizard.
- **Bitbucket Skip**: During the wizard, you can choose to skip Bitbucket configuration if you don't use it or want to add it later.

## pmflow setup bitbucket [--clear]

Manage Bitbucket configuration specifically.

- **`pmflow setup bitbucket`**: Launch the interactive Bitbucket setup.
- **`--clear`**: Remove the `bitbucket:` block from your config file and delete the app password from the OS keyring (`pmflow.bitbucket` service). This operation is idempotent.

**Security**: Bitbucket app passwords are held as `SecretString` end-to-end and stored securely in your OS keyring.

## pmflow doctor

The doctor command checks your environment and configuration for common issues.

### Bitbucket Status Matrix

| Config block | Keyring entry | Probe | Status | Meaning |
|--------------|---------------|-------|--------|---------|
| absent       | absent        | n/a   | OK     | bitbucket disabled |
| absent       | present       | n/a   | WARN   | orphan credentials — run `pmflow setup bitbucket --clear` |
| present      | absent        | n/a   | WARN   | misconfigured — run `pmflow setup bitbucket` |
| present      | present       | ok    | OK     | bitbucket configured |
| present      | present       | fail  | ERROR  | probe failed (network/auth) |

## Other commands

### pmflow config

Manage pmflow configuration files.

- **`pmflow config init [--path <PATH>] [--force]`**: Write an annotated YAML template to the default location or specified path. Use `--force` to overwrite existing files.
- **`pmflow config validate [--path <PATH>]`**: Load and merge configurations to check for semantic and syntax errors.
- **`pmflow config schema [--format <FORMAT>]`**: Print the JSON Schema for the configuration. Format can be `json` (default) or `yaml`.
- **`pmflow config show [--effective]`**: Print the resolved configuration with secrets redacted.

### pmflow fields

Manage JIRA field mappings.

- **`pmflow fields list`**: List all JIRA fields available in your instance.
- **`pmflow fields refresh`**: Refresh the local cache of JIRA fields.

(Use the global `--config <FILE>` flag — see [Global flags](#global-flags) — to point at a non-default config path.)

### pmflow (no subcommand)

Running `pmflow` with no subcommand launches the main TUI dashboard. There is no separate `tui` subcommand — the `Commands` enum in `crates/tui/src/cli/mod.rs` contains only `Setup`, `Doctor`, `Config`, and `Fields`; the bare invocation is the TUI entry point.

### Global flags

- **`--config <FILE>`**: Globally accepted on every subcommand by clap so that invocations like `pmflow setup --config ...` or `pmflow doctor --config ...` parse cleanly. Currently honored by the **bare TUI launch** (`pmflow`) and **`pmflow fields`** — both load the resolved configuration from this path. Other subcommands (`setup`, `doctor`, `config`) accept the flag at the parser level but resolve their own paths today (`setup` and `doctor` use the home directory; `config` operates on the path passed to its own subcommands).
