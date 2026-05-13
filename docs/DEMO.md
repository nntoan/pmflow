# Demo Recording Instructions

To maintain high-quality visual documentation, we use `asciinema` for recording terminal sessions and `svg-term-cli` to convert them into animated SVGs for the README.

## Prerequisites

- `asciinema`: `brew install asciinema`
- `svg-term-cli`: `npm install -g svg-term-cli`

## Recording Process

1.  **Prepare Environment**: Use a clean configuration and a standard terminal size (80x24 or 100x30).
    ```bash
    export PMFLOW_SHARED_CONFIG=examples/configs/pmflow-full.yaml
    ```
2.  **Start Recording**:
    ```bash
    asciinema rec demo/pmflow-tour.cast
    ```
3.  **Execute Tour**:
    - Start `pmflow`.
    - Wait 2 seconds for initial data load.
    - Navigate through the three dashboard zones using `Tab`.
    - Drill into an issue with `Enter`, then back with `Esc`.
    - Switch to the Alerts view with `a`.
    - Open the Chat with `c`, type "Show me high priority bugs", and wait for the response.
    - Quit with `q`.
4.  **Finish Recording**: Press `Ctrl-D` or type `exit` to stop `asciinema`.

## Post-Processing

Convert the `.cast` file to an animated SVG for embedding in GitHub:

```bash
svg-term --in demo/pmflow-tour.cast --out demo/pmflow-tour.svg --window --width 100 --height 30 --padding 20
```

## Tips for a Great Demo

- **Pacing**: Don't rush. Give the viewer time to see what's happening in each view.
- **Wait for AI**: LLM responses take time. This is expected and shows the real user experience.
- **Clean Data**: Use the provided `wiremock` fixtures if recording in a development environment to ensure consistent results.
