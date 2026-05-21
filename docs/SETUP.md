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

pmflow reads its configuration primarily from `~/.config/pmflow/pmflow.yaml` (run `pmflow setup` to populate it interactively). Reference `examples/configs/pmflow-minimal.yaml` for a base configuration.

**Required** for the JIRA integration:

- `JIRA_BASE_URL`
- `JIRA_EMAIL`
- `JIRA_API_TOKEN`

**Optional — only set if you opted into the Bitbucket integration** (see [Using pmflow without Bitbucket](#using-pmflow-without-bitbucket) below):

- `BITBUCKET_WORKSPACE`
- `BITBUCKET_USERNAME`
- `BITBUCKET_APP_PASSWORD`

If Bitbucket is disabled (no `bitbucket:` block in config and no keyring entry), pmflow runs normally without these variables; `pmflow doctor` will report `OK (bitbucket disabled)`.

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

## Using pmflow without Bitbucket

Bitbucket integration is entirely optional. You can choose to skip it during the initial setup or remove it later.

### Skipping during setup

When running the initial setup wizard (`pmflow setup`), you will be prompted for Bitbucket credentials. You can choose the **Skip** option to proceed without configuring Bitbucket.

### Adding Bitbucket later

If you skipped Bitbucket during the initial setup and want to add it later, run:

```bash
pmflow setup bitbucket
```

This will guide you through the interactive Bitbucket configuration.

### Removing Bitbucket

To remove Bitbucket configuration and delete credentials from your keyring, run:

```bash
pmflow setup bitbucket --clear
```

This command is idempotent and safe to run even if Bitbucket was not previously configured.

### Health Check (doctor)

You can verify your Bitbucket configuration status using the doctor command:

```bash
pmflow doctor
```

The Bitbucket row in the status matrix can show the following states:

| Config block | Keyring entry | Probe | Status | Meaning |
|--------------|---------------|-------|--------|---------|
| absent       | absent        | n/a   | OK     | bitbucket disabled |
| absent       | present       | n/a   | WARN   | orphan credentials — run `pmflow setup bitbucket --clear` |
| present      | absent        | n/a   | WARN   | misconfigured — run `pmflow setup bitbucket` |
| present      | present       | ok    | OK     | bitbucket configured |
| present      | present       | fail  | ERROR  | probe failed (network/auth) |

