# Contributing to OmniOps

Thank you for your interest in contributing to OmniOps. This guide outlines the development workflow and standards for this project.

## Setup

Before you start, ensure you have the Rust toolchain and the `rtk` shell wrapper installed. For complete installation and environment setup instructions, please see [docs/SETUP.md](docs/SETUP.md).

When configuring the project, you can find example configurations at `examples/configs/pmflow-minimal.yaml` and `examples/configs/pmflow-full.yaml`.

## Branching

This project uses a trunk-based development model. Create feature or bug fix branches from `main` and submit pull requests back to `main`.

Use the following naming conventions for branches:
- `feat/<short-description>` for new features
- `fix/<short-description>` for bug fixes
- `docs/<short-description>` for documentation changes
- `chore/<short-description>` for maintenance tasks

## Commits

We follow the [Conventional Commits](https://www.conventionalcommits.org) specification. Each commit should be atomic and represent a single logical unit of work.

Common types include:
- `feat:` for new features
- `fix:` for bug fixes
- `docs:` for documentation updates
- `chore:` for maintenance or build changes
- `refactor:` for code changes that neither fix a bug nor add a feature
- `test:` for adding or correcting tests
- `build:` for changes that affect the build system or external dependencies
- `ci:` for changes to CI configuration files and scripts

## Tests

All workspace tests must pass before you open a pull request. Use the `rtk` wrapper to run the following commands:

- Run tests: `rtk cargo test --workspace`
- Run linting: `rtk cargo clippy --workspace --all-targets -- -D warnings`
- Check formatting: `rtk cargo fmt --all -- --check`

## Pull Requests

Before submitting a pull request, please ensure your changes meet these requirements:

- All tests and linting checks pass.
- No `unsafe`, `as any`, or `#[allow(...)]` suppressions are used unless strictly necessary and documented.
- The PR contains one logical change.
- Commit messages follow the conventional commits format.
- Link the PR to a relevant issue if applicable.
