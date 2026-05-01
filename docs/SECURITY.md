# Security Model

Security is a core pillar of pmflow. The application is designed to handle sensitive project data and credentials securely in professional environments.

## Credential Handling

pmflow **never** stores passwords or API tokens in plain text on your filesystem.

- **OS Keyring Integration**: All credentials (JIRA tokens, Bitbucket passwords, LLM keys) are stored in your operating system's native secure storage:
  - macOS: Keychain
  - Linux: Secret Service (GNOME Keyring) or KWallet
  - Windows: Credential Manager
- **Zeroization**: Sensitive data is zeroized in memory as soon as it is no longer needed to prevent it from leaking into crash dumps or being swapped to disk.

## Read-Only Enforcement

pmflow is strictly a read-only tool.

- **API Usage**: All internal API clients are restricted to `GET` requests.
- **No Mutation Surface**: There is no code path in the application that allows for creating, updating, or deleting issues, pull requests, or comments on external platforms.
- **Type-System Guarantees**: The core data structures are designed to be immutable once fetched.

## Plugin Sandbox

Lua plugins run in a restricted execution environment.

- **Isolation**: Plugins cannot access the filesystem, network, or environment variables.
- **Resource Limits**: The Lua interpreter is configured with strict instruction limits to prevent a malicious or poorly written plugin from hanging the application.
- **Deterministic API**: Plugins can only interact with pmflow through a predefined, read-only API.

## Logging

- **Credential Scrubbing**: pmflow automatically scrubs common credential patterns from log files.
- **Local Logs**: Logs are stored locally at `~/.local/state/pmflow/pmflow.log` and are never uploaded to any external service.
- **Log Levels**: The default log level is `info`, which excludes sensitive project data. `debug` and `trace` levels may contain issue titles or PR descriptions.

## Networking

- **TLS Enforcement**: All communication with external APIs occurs over HTTPS.
- **Certificate Validation**: By default, pmflow validates all TLS certificates. This can only be disabled via an explicit `danger_accept_invalid_certs` flag in the configuration, which prints a warning at startup.
- **Proxy Support**: pmflow respects standard `HTTP_PROXY` and `HTTPS_PROXY` environment variables for corporate network compatibility.

## Audit Trail

While pmflow is read-only, all data access is logged. This provides an audit trail of which external APIs were accessed and when, assisting with compliance requirements.
