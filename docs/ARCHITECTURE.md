# Architecture

pmflow is a multi-crate Rust workspace designed for high performance, reliability, and extensibility. It uses an asynchronous architecture to aggregate data from multiple project management tools while maintaining a responsive TUI.

## Crate Map

The workspace is divided into several specialized crates:

- **pmflow-tui** (`crates/tui`): The main application entry point and Terminal User Interface.
- **pmflow-orchestrator** (`crates/orchestrator`): Coordinates data flow between the poller, cache, and UI.
- **pmflow-poller** (`crates/poller`): Background workers that fetch data from external APIs.
- **pmflow-cache** (`crates/cache`): Persistent SQLite-based storage for project data.
- **pmflow-domain** (`crates/domain`): Shared domain models (Issues, PRs, Sprints, etc.).
- **pmflow-common** (`crates/common`): Shared utilities, configuration logic, and error types.
- **pmflow-alerts** (`crates/alerts`): Core alert engine and rule evaluation logic.
- **pmflow-chat** (`crates/chat`): LLM-powered natural language query interface.
- **pmflow-llm** (`crates/llm`): LLM provider clients (OpenAI, Anthropic, etc.).
- **pmflow-plugins** (`crates/plugins`): Lua sandbox and plugin execution engine.
- **Client Crates**:
  - `jira_client`: JIRA REST API client.
  - `bitbucket_client`: Bitbucket REST API client.
  - `confluence_client`: Confluence REST API client.

## Data Flow

pmflow follows a unidirectional data flow pattern to ensure consistency and prevent race conditions.

1. **Poller**: The `poller` crate runs background tasks that periodically fetch data from JIRA, Bitbucket, and other sources.
2. **Cache**: Fetched data is normalized and stored in the SQLite `cache`. This ensures the application remains functional even when offline or when external APIs are slow.
3. **Orchestrator**: The `orchestrator` monitors the cache and alerts engine. When changes occur, it emits events to the UI.
4. **UI (TUI)**: The TUI follows the **MVU (Model-View-Update)** pattern (also known as The Elm Architecture).
   - **Model**: The current state of the application.
   - **View**: A pure function that renders the Model to the screen using Ratatui.
   - **Update**: Processes incoming events (user input or orchestrator messages) to produce a new Model.

## Threading Model

pmflow leverages `tokio` for its asynchronous runtime.

- **Main Thread**: Handles the TUI event loop and rendering. Rendering is synchronous but occurs frequently to provide a smooth 60 FPS experience.
- **Worker Threads**: The `poller` and `orchestrator` run on a dedicated thread pool managed by `tokio`. This prevents network I/O or heavy computation from blocking the UI.
- **Plugin Sandbox**: Lua plugins execute in a restricted sandbox. Each plugin call is executed on a worker thread to ensure the TUI remains responsive.

## Plugin Extension Points

The architecture defines four primary extension points for Lua plugins:

1. **Alert Rules**: Custom logic to trigger alerts based on cached project data.
2. **Widgets**: Custom TUI components that can be added to the dashboard.
3. **Slash Commands**: Natural language commands for the chat interface.
4. **Formatters**: Custom rendering logic for specific ticket types or fields.

## Event Topology

Internal communication occurs via `tokio::sync::mpsc` channels and `tokio::sync::broadcast` channels.

- **MPSC**: Used for point-to-point commands (e.g., TUI requesting a manual refresh).
- **Broadcast**: Used for system-wide notifications (e.g., "New Alert Triggered").

## Hit-region pattern (TUI mouse support)

Mouse routing in `pmflow-tui` uses a per-frame **hit-region table**
rather than walking a widget tree. The pattern (`crates/tui/src/mouse.rs`,
`crates/tui/tests/mouse.rs`) keeps mouse handling decoupled from the
ratatui widgets, which compute their own `Rect`s during render.

**Lifecycle (one render frame):**

1. `AppState::begin_frame()` clears `hit_regions: Vec<HitRegion>`.
2. While rendering, each interactive widget calls
   `app.register_hit_region(rect, HitTarget::…)` with the `Rect` it
   just laid out. Targets are `Tab(idx)`, `Zone(ZoneId)`,
   `AlertRow(idx)`, `ChatLink(url)`, `ChatScrollback`.
3. On a `crossterm::event::MouseEvent`,
   `MouseDispatcher::dispatch(event, &hit_regions)` walks the regions
   in **reverse** order — last-registered wins — and yields a
   `MouseOutcome::Action(_)` (folded into the MVU `Msg` stream) or
   `MouseOutcome::OpenUrl(_)` (stashed in `pending_open_url` and
   drained by the runtime via `open::that`).
4. `Shift+<anything>` events are explicitly **not** consumed so
   terminals can deliver native text-selection (copy/paste) even with
   mouse capture enabled.

This sidesteps z-ordering bookkeeping (overlays just register later),
keeps zone widgets independent of the mouse module, and lets tests
exercise mouse logic by constructing `MouseEvent` values directly with
no terminal init or render pass — see `crates/tui/tests/mouse.rs`.
