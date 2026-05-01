pmflow.register_alert_rule {
  id = "sample_stale_ticket",
  display_name = "Sample stale ticket alert",
  description = "Flags in-progress tickets from the sample plugin",
  evaluate = function(ctx)
    local alerts = {}
    for _, issue in ipairs(ctx.issues or {}) do
      if issue.status == "In Progress" then
        table.insert(alerts, {
          ticket_key = issue.key,
          severity = "warn",
          summary = "Sample plugin noticed active work: " .. issue.summary,
          facts = { assignee = issue.assignee or "unassigned", source = "sample" },
        })
      end
    end
    return alerts
  end,
}

pmflow.register_chat_command {
  name = "/sample",
  description = "Summarise sample plugin state",
  handler = function(args, ctx)
    return "sample:" .. tostring(#(ctx.issues or {})) .. ":" .. tostring(args[1] or "none")
  end,
}

pmflow.register_widget {
  id = "sample_widget",
  zone = "custom",
  title = "Sample Plugin Widget",
  render = function(ctx)
    return {
      kind = "table",
      data = {
        { label = "issues", value = #(ctx.issues or {}) },
        { label = "now", value = ctx.now },
      },
    }
  end,
}

pmflow.register_hook {
  event = "poll_complete",
  handler = function(event_data)
    _G.last_poll_complete = event_data.event
  end,
}
