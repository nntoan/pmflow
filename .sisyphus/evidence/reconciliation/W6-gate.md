# W6 Wave Gate — PASS

**HEAD**: `9248844 docs(demo): add pmflow-tour asciinema cast`
**Date**: 2026-05-13
**Baseline preserved**: 456 passed, 2 ignored ✓ (same as pre-W6 at 85aa6bd)

## Sub-task commits (atomic, chronological)

| Sub-task | Commit | Description |
|---|---|---|
| W6.L1 | `817257e` | LICENSE MIT |
| W6.P1 | `c4ca670` | 3 plugin examples (weekend-stuck, ticket-aging-widget, slack-bridge-stub) |
| W6.C1 | `3a7e18b` | Rename example configs to pmflow-*.yaml + shared-team variant + DEMO.md ref |
| —     | `7406064` | Aggregate W6 partial evidence |
| W6.L2 | `4235e5d` | CONTRIBUTING.md (Setup, Branching, Commits, Tests, Pull Requests) |
| W6.D1 | `a718abe` | docs/SETUP.md (Prerequisites, Install, Env, Build, Test, Run) |
| W6.D2 | `1ec25a7` | docs/CHAT_QUERY_SCHEMA.md (schema + 3 examples) |
| W6.X1 | `9248844` | demo/pmflow-tour.cast (asciinema v2, 34 events) |

## Deliverable presence verification

- ✓ `LICENSE` — MIT, 1063 bytes, `Copyright (c) 2026 nntoan`
- ✓ `CONTRIBUTING.md` — 5 required H2 sections
- ✓ `docs/SETUP.md` — 6 required H2 sections
- ✓ `docs/CHAT_QUERY_SCHEMA.md` — schema + 3 `### Example` headers
- ✓ `demo/pmflow-tour.cast` — asciinema v2 header validated, 34 output events
- ✓ `examples/plugins/{weekend-stuck,ticket-aging-widget,slack-bridge-stub}.lua` — all present
- ✓ `examples/configs/pmflow-{minimal,full,shared-team}.yaml` — 3 configs only
- ✓ Old `examples/configs/{minimal,full}.yaml` — REMOVED (renames via `R098`/`R091` in C1 commit)
- ✓ Stale ref grep across tracked `.md`, `.rs`, `.toml`, `.lua`, `.yaml` — **no stale refs**

## Workspace verification

- ✓ `rtk cargo fmt --all -- --check` — clean
- ✓ `rtk cargo clippy --workspace --all-targets -- -D warnings` — no issues
- ✓ `rtk cargo test --workspace` — **456 passed, 2 ignored** (86 suites, 19.13s)

## Notes

- W6.C1 had a parallel-staging incident where C1 + P1 fan-out collided into mixed commit `f568f30`. Recovered via soft-reset + explicit-path re-staging into two atomic commits. Rename detection restored via `git rm` of old paths in the C1 amend. See chain: `f568f30` (orphan, mixed) → `c4ca670` (P1 only) + `541fa5b` → `3a7e18b` (C1 only, amended with proper R098/R091 rename detection).
- W6.D2 sub-agent reported a false-positive UnknownError from background harness but artifacts were correctly written; orchestrator committed manually as `1ec25a7`.
- W6.X1 asciinema cast was hand-authored because no `asciinema` binary is installed; plan explicitly permits this fallback.

## Evidence files (force-added under `.sisyphus/evidence/reconciliation/`)

- `W6-partial.txt` — L1+P1+C1 aggregate
- `W6-L2-contributing.txt` — CONTRIBUTING H2 grep
- `W6-D1-setup.txt` — SETUP H2 grep
- `W6-D2-chat-schema.txt` — schema example count
- `W6-X1-cast.txt` — asciinema v2 header validation `ok`
