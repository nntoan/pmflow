# Changelog

All notable changes to this project will be documented in this file.

## [Unreleased]

### Added
- `pmflow setup bitbucket` subcommand with `--clear` option for targeted Bitbucket configuration management.
- Comprehensive Bitbucket status matrix in `pmflow doctor` (OK-probe / OK-disabled / WARN-orphan-creds / WARN-misconfigured / ERROR-probe-failed).
- TUI placeholder card in Zone B B4 when Bitbucket is disabled to prevent layout shifts.
- Global `--config <FILE>` flag now parses on every subcommand (previously only on `pmflow fields`); currently honored by the bare TUI launch and `pmflow fields`.

### Changed
- Bitbucket integration is now optional. orchestrator, poller, chat, and alerts now accept `Option<BitbucketClient>`.
- Initial setup wizard (`pmflow setup`) now offers a **Skip** prompt at the Bitbucket step.
- Adopted absence-of-block semantics for disabling Bitbucket; removed the `bitbucket.enabled` flag from configuration.

