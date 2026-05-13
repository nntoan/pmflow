-- weekend-stuck.lua
-- Alert rule example that flags tickets that were last updated on a weekend
-- and have remained untouched for more than 48 hours.

local function parse_rfc3339(value)
  if type(value) ~= "string" then
    return nil
  end

  local year, month, day, hour, minute, second = value:match("^(%d%d%d%d)%-(%d%d)%-(%d%d)T(%d%d):(%d%d):(%d%d)")
  if not year then
    return nil
  end

  return os.time({
    year = tonumber(year),
    month = tonumber(month),
    day = tonumber(day),
    hour = tonumber(hour),
    min = tonumber(minute),
    sec = tonumber(second),
  })
end

pmflow.register_alert_rule {
  id = "weekend_stuck",
  display_name = "Weekend stuck tickets",
  description = "Detects tickets unchanged over the weekend and raises a warning alert",
  evaluate = function(ctx)
    local alerts = {}
    local now_ts = parse_rfc3339(ctx.now) or os.time()

    for _, ticket in ipairs(ctx.issues or {}) do
      local updated_ts = parse_rfc3339(ticket.updated_at)
      if updated_ts then
        local weekday = os.date("%A", updated_ts)
        local age_seconds = now_ts - updated_ts

        if (weekday == "Saturday" or weekday == "Sunday") and age_seconds > (48 * 60 * 60) then
          table.insert(alerts, {
            ticket_key = ticket.key,
            severity = "warn",
            summary = "Weekend stuck: " .. ticket.key .. " has not moved since " .. ticket.updated_at,
            facts = {
              status = ticket.status,
              assignee = ticket.assignee or "unassigned",
              updated_at = ticket.updated_at,
            },
          })
        end
      end
    end

    return alerts
  end,
}
