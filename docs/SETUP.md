# Setup Guide

This guide covers everything you need to get pmflow running on your machine, from initial prerequisites to launching the TUI.

## Prerequisites

To build and run pmflow, ensure you have the following installed:

- **Rust Toolchain**: version `stable`, as specified in `rust-toolchain.toml`.
- **Git**: for source control and versioning.
- **rtk wrapper**: the shell wrapper used for repository management.
- **asciinema viewer**: (optional) for viewing the demo cast.

## Install

The `rtk` wrapper is provided in this repository. Ensure it is on your PATH. You can add it temporarily to your current session or permanently in your shell profile:

```bash
export PATH="$PATH:/path/to/omniops/bin"
```

Replace `/path/to/omniops/bin` with the actual path to the directory containing the `rtk` script.

## Env

pmflow requires several environment variables for JIRA and Bitbucket integration. You should reference `examples/configs/pmflow-minimal.yaml` for a base configuration. The following variables are needed:

- `JIRA_BASE_URL`
- `JIRA_EMAIL`
- `JIRA_API_TOKEN`
- `BITBUCKET_WORKSPACE`
- `BITBUCKET_USERNAME`
- `BITBUCKET_APP_PASSWORD`

Ensure these are set in your environment before running the application.

## Build

To build the entire workspace, run:

```bash
rtk cargo build --workspace
```

## Test

Run the following commands to ensure everything is working correctly and follow the project's standards:

```bash
rtk cargo test --workspace
rtk cargo clippy --workspace --all-targets -- -D warnings
rtk cargo fmt --all -- --check
```

## Run

To launch the pmflow TUI with a minimal configuration, use:

```bash
rtk cargo run -p pmflow-tui -- --config examples/configs/pmflow-minimal.yaml
```

For more advanced configurations, you can use `examples/configs/pmflow-full.yaml` as a reference.
