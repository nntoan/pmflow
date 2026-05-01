# pmflow

pmflow is a terminal-based project management dashboard and automation tool designed for engineering leads and project managers who live in the terminal. It provides a unified, read-only view of your project's health by aggregating data from JIRA, Bitbucket, Confluence, and Tempo.

## Key Features

- **Unified Dashboard**: Real-time TUI dashboard showing sprint progress, PR status, and team velocity.
- **Intelligent Alerts**: Automated alert engine that detects blockers, stale PRs, and scope creep.
- **AI-Powered Chat**: Natural language interface to query your project data using LLMs.
- **Plugin System**: Extendable via Lua for custom alert rules, widgets, and commands.
- **Secure by Design**: Read-only access to APIs, OS keyring integration, and sandboxed plugins.

## Installation

### From Source

Ensure you have the Rust toolchain installed.

```bash
cargo install --locked --git https://github.com/nntoan/pmflow pmflow-tui
```

### Pre-built Binaries

Download the latest release for your platform from the [Releases](https://github.com/nntoan/pmflow/releases) page.

## Quick Start

1. **Initialize Configuration**:
   ```bash
   pmflow setup
   ```
   This will guide you through setting up your JIRA, Bitbucket, and LLM credentials. Credentials are stored securely in your OS keyring.

2. **Configure Projects**:
   Edit `~/.config/pmflow/pmflow.yaml` to include your project keys and dashboard preferences. See [CONFIG.md](docs/CONFIG.md) for details.

3. **Run pmflow**:
   ```bash
   pmflow
   ```

## Architecture

pmflow follows a modular architecture with an asynchronous poller, a local SQLite cache, and a Terminal User Interface (TUI) built with Ratatui.

```ascii
      ┌──────────┐      ┌──────────────┐      ┌──────────┐
      │  JIRA    │◄─────┤              │      │          │
      ├──────────┤      │    Poller    │─────▶│  SQLite  │
      │Bitbucket │◄─────┤    Crates    │      │  Cache   │
      └──────────┘      └──────────────┘      └────┬─────┘
                                                   │
      ┌──────────┐      ┌──────────────┐      ┌────▼─────┐
      │  Lua     │◀────▶│ Orchestrator │◀────▶│   TUI    │
      │ Plugins  │      │    Crate     │      │  (MVU)   │
      └──────────┘      └──────────────┘      └──────────┘
```

See [ARCHITECTURE.md](docs/ARCHITECTURE.md) for a deep dive into the crate structure and data flow.

## Documentation

- [ARCHITECTURE.md](docs/ARCHITECTURE.md): Technical overview and crate map.
- [CONFIG.md](docs/CONFIG.md): Configuration reference and environment variables.
- [PLUGINS.md](docs/PLUGINS.md): Lua plugin API and sandbox limits.
- [SECURITY.md](docs/SECURITY.md): Security model and credential handling.
- [KEYMAP.md](docs/KEYMAP.md): Default keybindings and navigation.
- [DEMO.md](docs/DEMO.md): Instructions for recording and viewing demos.

## Status

pmflow is currently in **Alpha**. The core data model and TUI are stable, but the plugin API and LLM integrations are subject to change.

## License

This project is licensed under the MIT License - see the LICENSE file for details.
