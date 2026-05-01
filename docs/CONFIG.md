# Configuration Reference

pmflow uses a layered YAML configuration system with support for environment variable substitution and hot-reloading.

## Configuration Files

The application looks for configuration files in the following order (later files override earlier ones):

1.  **Shared Config**: Specified via `--config` CLI flag or `PMFLOW_SHARED_CONFIG` environment variable. Defaults to `./pmflow.yaml` or `~/.config/pmflow/pmflow.yaml`.
2.  **Local Config**: `~/.config/pmflow/local.yaml`. This file is deep-merged on top of the shared config and is intended for personal overrides.

## Environment Substitution

Any string value in the YAML configuration can include environment variable placeholders:
- `${VAR}`: Replaced with the value of `VAR`.
- `${VAR:-default}`: Replaced with the value of `VAR`, or `default` if `VAR` is unset.

## Config Field Reference

### JIRA (`jira`)
- `base_url` (string): The base URL of your JIRA instance (e.g., `https://your-domain.atlassian.net`).
- `project_key` (string): Your primary JIRA project key.
- `api_token` (string, optional): API token if not using OS keyring. **Not recommended.**

### Bitbucket (`bitbucket`)
- `base_url` (string): Base URL of Bitbucket API.
- `workspace` (string): Bitbucket workspace name.

### Confluence (`confluence`)
- `base_url` (string): Base URL of Confluence instance.
- `space_key` (string): Primary Confluence space key.

### LLM (`llm`)
- `provider` (string): LLM provider (`openai`, `anthropic`, `ollama`).
- `base_url` (string): API base URL for the provider.
- `model` (string): The specific model to use (e.g., `gpt-4`).
- `max_tokens` (integer): Maximum tokens for responses.

### Projects (`projects`)
- `include` (list of strings): List of JIRA project keys to include.
- `exclude` (list of strings): List of JIRA project keys to exclude.
- `overrides` (map): Key-value pairs for project-specific settings.

### Dashboards (`dashboards`)
- `zones` (list of strings): Dashboard layout zones to enable.
- `widgets` (list of strings): Widgets to display on the dashboard.

### Alerts (`alerts`)
- `thresholds` (map): Key-value pairs defining numeric thresholds for alert triggers (e.g., `stale_pr_days: 3`).

### Notifications (`notifications`)
- `desktop` (boolean): Enable desktop notifications.
- `teams_webhook_url` (string, optional): Microsoft Teams webhook for alerts.
- `webhook_url` (string, optional): Generic webhook for alerts.
- `throttle_seconds` (integer): Minimum time between duplicate notifications.

### Plugins (`plugins`)
- `paths` (list of strings): Directories to scan for Lua plugins.

### Chat (`chat`)
- `default_depth` (integer): Default search depth for project context.
- `confirm_above_tokens` (integer): Prompt for confirmation if the context exceeds this size.

### TUI (`tui`)
- `mouse` (boolean): Enable mouse support in the TUI.
- `timezone` (string): Timezone for date display (e.g., `UTC`, `Local`).
- `keymap_vi` (boolean): Enable Vi-style keybindings.

### HTTP (`http`)
- `max_concurrent` (integer, optional): Limit maximum concurrent API requests.

### TLS (`tls`)
- `danger_accept_invalid_certs` (boolean): Disable TLS certificate verification. **Security risk.**
- `ca_bundle_path` (string, optional): Path to a custom CA certificate bundle.

### Logging (`logging`)
- `level` (string): Log level (`trace`, `debug`, `info`, `warn`, `error`). Default: `info`.
- `retention_days` (integer): Number of days to keep log files. Default: `7`.

## CLI Commands

- `pmflow config init`: Create a default configuration file.
- `pmflow config validate`: Check your configuration for errors and unknown fields.
- `pmflow config schema`: Print the JSON Schema for the configuration file.
- `pmflow config show`: Print the active configuration after merging and substitution.
