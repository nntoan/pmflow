# Plugin System

pmflow can be extended using Lua plugins. The plugin system allows you to define custom alert rules, dashboard widgets, chat commands, and formatters.

## Lua Sandbox

Plugins execute in a highly restricted Lua 5.4 sandbox to ensure security and stability.

- **No OS access**: `os.execute`, `os.exit`, `os.rename`, etc., are unavailable.
- **No I/O access**: `io.open`, `io.read`, `io.write` are unavailable.
- **No external modules**: `require` is disabled.
- **Memory & CPU limits**: Plugins are subject to execution time limits to prevent blocking the UI.

## Extension Points

### 1. Alert Rules
Define custom logic to trigger alerts. Your script should register a callback that receives project data.

```lua
-- Example Alert Rule
register_alert_rule("stale_tickets", function(context)
    local alerts = {}
    for _, issue in ipairs(context.issues) do
        if issue.status == "In Progress" and issue.updated_days_ago > 7 then
            table.insert(alerts, {
                level = "warning",
                message = "Ticket " .. issue.key .. " has been in progress for 7+ days",
                issue_key = issue.key
            })
        end
    end
    return alerts
end)
```

### 2. Dashboard Widgets
Define custom widgets to display specialized metrics.

```lua
register_widget("velocity_stat", function(context)
    return {
        title = "Team Velocity",
        content = "Average: " .. context.velocity.avg .. " pts/sprint",
        color = "cyan"
    }
end)
```

### 3. Slash Commands
Add custom commands to the AI chat interface.

```lua
register_chat_command("standup", function(args)
    -- args is a list of strings
    return "Generating standup summary for " .. (args[1] or "current team") .. "..."
end)
```

### 4. Formatters
Override how specific fields or ticket types are rendered in the TUI.

## Hot-Reload

pmflow monitors the plugin directories specified in your config. Saving a `.lua` file will automatically reload the plugin and update the TUI state.

## Debugging

Use the `print()` function within your Lua scripts to output debug information to the `pmflow` log file. View logs with:

```bash
tail -f ~/.local/state/pmflow/pmflow.log
```

## Example Plugin

See `examples/plugins/hello_alert.lua` for a complete, documented example of an alert rule plugin.
